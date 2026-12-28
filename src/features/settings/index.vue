<template>
  <section class="settings-view">
    <header class="settings-view__header">
      <div>
        <h1>设置</h1>
      </div>
      <div class="settings-view__header-actions">
        <button
          class="settings-view__check-update"
          type="button"
          @click="$emit('check-update')"
        >
          <RefreshCw :size="16" />
          <div class="text settings-btn-label">检查更新</div>
        </button>
      </div>
    </header>
    <nav class="settings-view__tabs">
      <button
        v-for="tab in tabs"
        :key="tab.id"
        :class="[
          'settings-view__tab',
          { 'settings-view__tab--active': activeTab === tab.id }
        ]"
        type="button"
        @click="activeTab = tab.id"
      >
        <component :is="tab.icon" :size="15" />
        <span class="tab-label settings-btn-label">{{ tab.label }}</span>
      </button>
      <ThemeSlot
        name="page.accent"
        :context="{ viewId: 'settings', align: 'end' }"
      />
    </nav>

    <div class="settings-view__content">
      <section
        v-if="activeTab === 'directories'"
        class="settings-view__panel settings-feature-panel"
        aria-label="目录设置"
      >
        <div class="settings-feature-list">
          <article
            v-for="item in directoryItems"
            :key="item.id"
            class="settings-feature-card settings-directory-card"
          >
            <div class="settings-directory-heading">
              <div class="settings-feature-main">
                <div class="settings-feature-icon" aria-hidden="true">
                  <component :is="item.icon" :size="24" />
                </div>
                <div class="settings-feature-copy">
                  <h3 class="settings-feature-title">{{ item.title }}</h3>
                  <p class="settings-feature-description">
                    {{ item.description }}
                  </p>
                </div>
              </div>
              <span
                v-if="item.id !== 'dataPath'"
                class="settings-directory-status"
                :class="{ 'settings-directory-detected': item.installed }"
              >
                {{ item.installed ? "已检测" : "未检测" }}
              </span>
            </div>

            <div class="settings-view__field">
              <label
                class="settings-directory-label"
                :for="`settings-path-${item.id}`"
              >
                目录路径
              </label>
              <div class="settings-directory-path-row">
                <input
                  :id="`settings-path-${item.id}`"
                  class="settings-directory-input"
                  v-model.trim="item.paths[item.id]"
                  type="text"
                  spellcheck="false"
                  :placeholder="item.defaultPath"
                  @change="saveDirectoryPath(item.id, item.paths[item.id])"
                  @keydown.enter="$event.target.blur()"
                />
                <div class="settings-feature-actions">
                  <div class="settings-feature-buttons">
                    <button
                      class="settings-feature-btn"
                      type="button"
                      :aria-label="`选择${item.title}`"
                      @click="selectDirectory(item.id, item.paths[item.id])"
                    >
                      <FolderOpen :size="15" /><span class="settings-btn-label"
                        >选择</span
                      >
                    </button>
                    <button
                      class="settings-feature-btn"
                      type="button"
                      :aria-label="`恢复${item.title}默认值`"
                      title="恢复默认目录"
                      @click="saveDirectoryPath(item.id, item.defaultPath)"
                    >
                      <RotateCcw :size="15" /><span class="settings-btn-label"
                        >默认</span
                      >
                    </button>
                    <button
                      class="settings-feature-btn"
                      type="button"
                      :aria-label="`打开${item.title}`"
                      :disabled="!item.paths[item.id]"
                      @click="$emit('open-path', item.paths[item.id])"
                    >
                      <ExternalLink :size="15" /><span
                        class="settings-btn-label"
                        >打开</span
                      >
                    </button>
                  </div>
                </div>
              </div>
            </div>

            <dl class="settings-directory-meta">
              <div
                v-if="item.id === 'dataPath'"
                class="settings-directory-meta-row"
              >
                <dt class="settings-directory-meta-label">启动配置</dt>
                <dd class="settings-directory-meta-value">
                  {{ appSettings.settingsFilePath || "未记录" }}
                </dd>
              </div>
              <template v-else>
                <div
                  v-if="
                    item.detectedPath &&
                    item.detectedPath !== item.paths[item.id]
                  "
                  class="settings-directory-meta-row"
                >
                  <dt class="settings-directory-meta-label">检测到的目录</dt>
                  <dd class="settings-directory-meta-value">
                    {{ item.detectedPath }}
                  </dd>
                </div>
                <div class="settings-directory-meta-row">
                  <dt class="settings-directory-meta-label">Skill 目录</dt>
                  <dd class="settings-directory-meta-value">
                    {{ item.skillsPath || "未检测" }}
                  </dd>
                </div>
              </template>
            </dl>
            <p
              v-if="item.id === 'dataPath' && appSettings.restartRequired"
              class="settings-view__warning"
              role="status"
            >
              Data 目录已更新，重启应用后生效。
            </p>
          </article>
          <AntigravityCliSettings
            v-model="draft.antigravityCliPath"
            @save="(path) => saveChanges({ antigravityCliPath: path })"
          />
          <WorkBuddySettingsSection />
          <article
            v-if="antigravityConfigDirectories.length"
            class="settings-feature-card settings-directory-card"
          >
            <div class="settings-feature-main">
              <div class="settings-feature-icon" aria-hidden="true">
                <FolderOpen :size="24" />
              </div>
              <div class="settings-feature-copy">
                <h3 class="settings-feature-title">Antigravity 配置目录</h3>
              </div>
            </div>
            <div
              v-for="(directory, index) in antigravityConfigDirectories"
              :key="directory.path"
              class="settings-view__field"
            >
              <label
                class="settings-directory-label"
                :for="`settings-antigravity-path-${index}`"
              >
                {{ directory.label }}
              </label>
              <div class="settings-directory-path-row">
                <input
                  :id="`settings-antigravity-path-${index}`"
                  class="settings-directory-input"
                  type="text"
                  :value="directory.path"
                  readonly
                />
                <div class="settings-feature-actions">
                  <div class="settings-feature-buttons">
                    <button
                      class="settings-feature-btn"
                      type="button"
                      :aria-label="`打开${directory.label}`"
                      @click="$emit('open-path', directory.path)"
                    >
                      <ExternalLink :size="15" /><span
                        class="settings-btn-label"
                        >打开</span
                      >
                    </button>
                  </div>
                </div>
              </div>
            </div>
          </article>
        </div>
      </section>

      <section
        v-else-if="activeTab === 'data'"
        class="settings-view__panel settings-feature-panel settings-data-panel"
      >
        <div class="settings-data-quick-grid">
          <article class="settings-data-card settings-data-backup-card">
            <div class="settings-data-card-head">
              <div class="settings-data-icon" aria-hidden="true">
                <Download :size="22" />
              </div>
              <div class="settings-data-copy">
                <h3 class="settings-data-title">快速备份</h3>
              </div>
            </div>
            <p class="settings-data-status">
              <Clock :size="14" aria-hidden="true" />
              <span>
                {{
                  latestBackupTime
                    ? `上次备份：${formatFriendlyBackupTime(latestBackupTime)} · 共 ${localBackups.length} 份本地备份`
                    : "尚未创建本地备份"
                }}
              </span>
            </p>
            <div class="settings-data-card-actions">
              <button
                class="settings-data-btn settings-data-btn-primary"
                type="button"
                :disabled="pending"
                @click="$emit('local-backup-now')"
              >
                <Download :size="15" />
                <span>立即备份</span>
              </button>
              <button
                class="settings-data-btn"
                type="button"
                :disabled="pending"
                @click="$emit('export-data')"
              >
                <FolderOpen :size="15" />
                <span>导出为文件</span>
              </button>
            </div>
          </article>

          <article class="settings-data-card settings-data-restore-card">
            <div class="settings-data-card-head">
              <div class="settings-data-icon" aria-hidden="true">
                <RotateCcw :size="22" />
              </div>
              <div class="settings-data-copy">
                <h3 class="settings-data-title">快速恢复</h3>
              </div>
              <button
                class="settings-data-btn"
                type="button"
                :disabled="pending"
                @click="$emit('restore-data')"
              >
                <Upload :size="15" />
                <span>从文件恢复</span>
              </button>
            </div>

            <div
              v-if="recentLocalBackups.length"
              class="settings-data-recent-list"
              role="list"
              aria-label="最近的本地备份"
            >
              <div
                v-for="(backup, index) in recentLocalBackups"
                :key="backup.id"
                class="settings-data-recent-item"
                role="listitem"
              >
                <div class="settings-data-recent-info" :title="backup.fileName">
                  <div class="settings-data-recent-title">
                    <span data-emphasis>
                      {{ formatFriendlyBackupTime(backup.createdAt) }}
                    </span>
                    <span v-if="index === 0" class="settings-data-recent-badge">
                      最新
                    </span>
                  </div>
                  <span class="settings-data-recent-meta">
                    {{ formatBackupSize(backup.size) }} ·
                    {{ formatBackupTime(backup.createdAt) }}
                  </span>
                </div>
                <button
                  class="settings-data-btn settings-data-btn-soft"
                  type="button"
                  :disabled="pending"
                  @click="$emit('local-backup-restore', backup)"
                >
                  <Upload :size="14" />
                  <span>恢复</span>
                </button>
              </div>
            </div>
            <p v-else class="settings-data-empty">暂无本地备份</p>

            <div class="settings-data-restore-foot">
              <span v-if="localBackups.length" class="settings-data-foot-meta">
                共 {{ localBackups.length }} 份
              </span>
              <span v-else></span>
              <div class="settings-data-foot-actions">
                <button
                  class="settings-data-link"
                  type="button"
                  :disabled="pending"
                  @click="$emit('local-backups-refresh')"
                >
                  刷新
                </button>
                <button
                  class="settings-data-link"
                  type="button"
                  aria-haspopup="dialog"
                  @click="activeDataSettings = 'localBackup'"
                >
                  全部历史与目录
                </button>
              </div>
            </div>
          </article>
        </div>

        <article class="settings-data-strip">
          <div class="settings-data-strip-main">
            <div class="settings-data-strip-icon" aria-hidden="true">
              <HardDrive :size="19" />
            </div>
            <div class="settings-data-copy">
              <h3 class="settings-data-strip-title">自动定期备份</h3>
              <p class="settings-data-desc">
                {{
                  draft.localBackup.enabled
                    ? `每 ${draft.localBackup.intervalMinutes} 分钟 · 最多保留 ${draft.localBackup.maxCount} 份`
                    : "已暂停"
                }}
              </p>
            </div>
          </div>
          <div class="settings-data-strip-actions">
            <button
              class="settings-data-btn"
              type="button"
              aria-haspopup="dialog"
              @click="activeDataSettings = 'localBackup'"
            >
              <Settings :size="15" />
              <span>设置</span>
            </button>
            <button
              class="settings-data-switch"
              :class="{
                'settings-data-switch-active': draft.localBackup.enabled
              }"
              type="button"
              role="switch"
              aria-label="启用自动定期备份"
              :aria-checked="draft.localBackup.enabled"
              :disabled="pending"
              @click="toggleLocalBackup"
            >
              <span class="settings-data-switch-thumb"></span>
            </button>
          </div>
        </article>

        <section class="settings-data-cloud" aria-label="云端同步">
          <div class="settings-data-section-head">
            <h3 class="settings-data-section-title">云端备份与同步</h3>
          </div>
          <div class="settings-data-cloud-list">
            <article
              v-for="syncItem in cloudSyncItems"
              :key="syncItem.settingKey"
              class="settings-data-strip"
            >
              <div class="settings-data-strip-main">
                <div class="settings-data-strip-icon" aria-hidden="true">
                  <Cloud :size="19" />
                </div>
                <div class="settings-data-copy">
                  <div class="settings-data-cloud-heading">
                    <h4 class="settings-data-strip-title">
                      {{ syncItem.label }}
                    </h4>
                    <span
                      class="settings-data-cloud-tag"
                      :class="{
                        'settings-data-cloud-tag-ready':
                          isCloudConfigured(syncItem)
                      }"
                    >
                      {{ isCloudConfigured(syncItem) ? "已连接" : "未连接" }}
                    </span>
                  </div>
                  <p
                    v-if="isCloudConfigured(syncItem)"
                    class="settings-data-desc"
                  >
                    {{
                      draft[syncItem.settingKey].lastUpdatedAt
                        ? `上次备份：${formatFriendlyBackupTime(draft[syncItem.settingKey].lastUpdatedAt)}`
                        : "尚未备份"
                    }}
                  </p>
                </div>
              </div>
              <div class="settings-data-strip-actions">
                <template v-if="isCloudConfigured(syncItem)">
                  <button
                    class="settings-data-btn settings-data-btn-soft"
                    type="button"
                    :disabled="pending"
                    :aria-label="`备份到${syncItem.label}`"
                    @click="emitCloudSync('push-cloud-data', syncItem)"
                  >
                    <UploadCloud :size="15" />
                    <span>备份到云端</span>
                  </button>
                  <button
                    class="settings-data-btn"
                    type="button"
                    :disabled="pending"
                    :aria-label="`从${syncItem.label}恢复`"
                    @click="emitCloudSync('pull-cloud-data', syncItem)"
                  >
                    <DownloadCloud :size="15" />
                    <span>从云端恢复</span>
                  </button>
                  <button
                    class="settings-data-btn"
                    type="button"
                    :disabled="pending"
                    :aria-label="`查看${syncItem.label}备份内容`"
                    @click="emitCloudSync('inspect-cloud-data', syncItem)"
                  >
                    <Eye :size="15" />
                    <span>查看内容</span>
                  </button>
                  <button
                    class="settings-data-btn"
                    type="button"
                    aria-haspopup="dialog"
                    :aria-label="`设置${syncItem.label}`"
                    @click="activeDataSettings = syncItem.settingKey"
                  >
                    <Settings :size="15" />
                    <span>设置</span>
                  </button>
                </template>
                <button
                  v-else
                  class="settings-data-btn settings-data-btn-soft"
                  type="button"
                  aria-haspopup="dialog"
                  :aria-label="`连接${syncItem.label}`"
                  @click="activeDataSettings = syncItem.settingKey"
                >
                  <Settings :size="15" />
                  <span>连接账号</span>
                </button>
              </div>
            </article>
          </div>
        </section>

        <BaseModal
          v-if="activeDataSettings === 'localBackup'"
          class="settings-data-modal"
          title="本地备份设置与历史"
          role="dialog"
          aria-modal="true"
          aria-label="本地备份设置与历史"
          @close="activeDataSettings = ''"
        >
          <div class="settings-data-details">
            <div class="settings-data-fields">
              <label class="settings-view__field">
                <span>备份间隔（分钟）</span>
                <input
                  v-model.number="draft.localBackup.intervalMinutes"
                  type="number"
                  required
                  min="1"
                  step="1"
                  @change="
                    $event.target.reportValidity() &&
                    saveChanges({
                      localBackup: {
                        intervalMinutes: draft.localBackup.intervalMinutes
                      }
                    })
                  "
                  @keydown.enter="$event.target.blur()"
                />
              </label>
              <label class="settings-view__field">
                <span>最多保留（份）</span>
                <input
                  v-model.number="draft.localBackup.maxCount"
                  type="number"
                  required
                  min="1"
                  step="1"
                  @change="
                    $event.target.reportValidity() &&
                    saveChanges({
                      localBackup: { maxCount: draft.localBackup.maxCount }
                    })
                  "
                  @keydown.enter="$event.target.blur()"
                />
              </label>
            </div>

            <div class="settings-view__backup-directory">
              <span>{{ localBackupDirectory || "尚未创建本地备份目录" }}</span>
              <button
                type="button"
                :disabled="!localBackupDirectory"
                @click="$emit('open-path', localBackupDirectory)"
              >
                <FolderOpen :size="16" />
                <span class="settings-btn-label">打开目录</span>
              </button>
            </div>

            <div class="settings-data-actions">
              <button
                type="button"
                :disabled="pending"
                @click="$emit('local-backups-refresh')"
              >
                <RotateCcw :size="16" />
                <span class="settings-btn-label">刷新列表</span>
              </button>
            </div>

            <div class="settings-view__backup-list">
              <article
                v-if="!sortedLocalBackups.length"
                class="settings-view__backup-empty"
              >
                暂无本地备份。
              </article>
              <article
                v-for="backup in sortedLocalBackups"
                :key="backup.id"
                class="settings-view__backup-item"
              >
                <div :title="backup.fileName">
                  <span data-emphasis>
                    {{ formatFriendlyBackupTime(backup.createdAt) }}
                  </span>
                  <span>
                    {{ formatBackupSize(backup.size) }} · {{ backup.fileName }}
                  </span>
                </div>
                <button
                  type="button"
                  :disabled="pending"
                  @click="$emit('local-backup-restore', backup)"
                >
                  <Upload :size="16" />
                  <span class="settings-btn-label">恢复</span>
                </button>
              </article>
            </div>
          </div>
        </BaseModal>

        <BaseModal
          v-if="activeCloudSettings"
          class="settings-data-modal"
          :title="`${activeCloudSettings.label}同步配置`"
          role="dialog"
          aria-modal="true"
          :aria-label="`${activeCloudSettings.label}同步配置`"
          @close="activeDataSettings = ''"
        >
          <div class="settings-data-details">
            <div class="settings-data-fields">
              <label class="settings-view__field">
                <span>WebDAV 地址</span>
                <input
                  v-model.trim="draft[activeCloudSettings.settingKey].webdavUrl"
                  type="text"
                  @change="
                    saveChanges({
                      [activeCloudSettings.settingKey]: {
                        webdavUrl:
                          draft[activeCloudSettings.settingKey].webdavUrl
                      }
                    })
                  "
                  @keydown.enter="$event.target.blur()"
                />
              </label>
              <label class="settings-view__field">
                <span>备份文件名</span>
                <input
                  v-model.trim="draft[activeCloudSettings.settingKey].fileName"
                  type="text"
                  @change="
                    saveChanges({
                      [activeCloudSettings.settingKey]: {
                        fileName: draft[activeCloudSettings.settingKey].fileName
                      }
                    })
                  "
                  @keydown.enter="$event.target.blur()"
                />
              </label>
              <label class="settings-view__field">
                <span>{{ activeCloudSettings.accountLabel }}</span>
                <input
                  v-model.trim="draft[activeCloudSettings.settingKey].username"
                  type="text"
                  @change="
                    saveChanges({
                      [activeCloudSettings.settingKey]: {
                        username: draft[activeCloudSettings.settingKey].username
                      }
                    })
                  "
                  @keydown.enter="$event.target.blur()"
                />
              </label>
              <label class="settings-view__field">
                <span>应用密码</span>
                <el-input
                  v-model="draft[activeCloudSettings.settingKey].password"
                  type="password"
                  show-password
                  @change="
                    saveChanges({
                      [activeCloudSettings.settingKey]: {
                        password: draft[activeCloudSettings.settingKey].password
                      }
                    })
                  "
                />
              </label>
            </div>
          </div>
        </BaseModal>
      </section>

      <section
        v-else-if="activeTab === 'agents'"
        class="settings-view__panel settings-feature-panel"
      >
        <div class="settings-feature-list">
          <LocalModelExtension />
          <AssistantExtension
            :model-value="draft.agents.assistant"
            :service-mode="true"
            :providers="assistantCatalog?.providers || providers"
            :codex-accounts="assistantCatalog?.codexAccounts || codexAccounts"
            :runtime-models="assistantCatalog?.runtimeModels || runtimeModels"
            :pending="pending"
            :open-request="assistantRequest"
            @save="saveChanges({ agents: { assistant: $event } })"
          />
          <ScreenshotExtension
            :service-mode="true"
            :providers="providers"
            :codex-accounts="codexAccounts"
            :runtime-models="runtimeModels"
          />
          <article
            class="settings-feature-card"
            tabindex="0"
            role="button"
            aria-label="进入划词翻译配置"
            @click="showTranslationConfigModal = true"
            @keydown.enter="showTranslationConfigModal = true"
            @keydown.space.prevent="showTranslationConfigModal = true"
          >
            <div class="settings-feature-main">
              <div class="settings-feature-icon"><Languages :size="24" /></div>
              <div class="settings-feature-copy">
                <h3 class="settings-feature-title">划词翻译</h3>
                <p class="settings-feature-description">
                  选中文本后右键翻译，支持查看翻译历史和消耗记录。
                </p>
              </div>
            </div>
            <div class="settings-feature-divider"></div>
            <div class="settings-feature-actions" @click.stop @keydown.stop>
              <div class="settings-feature-buttons">
                <button
                  class="settings-feature-btn"
                  type="button"
                  @click="showTranslationHistoryModal = true"
                >
                  <Clock :size="15" />
                  <span class="settings-btn-label">使用记录</span>
                </button>
                <button
                  class="settings-feature-btn"
                  type="button"
                  @click="showTranslationConfigModal = true"
                >
                  <Settings :size="15" />
                  <span class="settings-btn-label">配置</span>
                </button>
              </div>
              <div class="settings-feature-switch-row">
                <button
                  class="settings-feature-switch"
                  :class="{
                    'settings-feature-switch-active':
                      draft.agents.translation.enabled
                  }"
                  type="button"
                  role="switch"
                  aria-label="启用划词翻译"
                  :aria-checked="draft.agents.translation.enabled"
                  :disabled="pending"
                  @click="toggleTranslationAgent"
                >
                  <span class="settings-feature-switch-thumb"></span>
                </button>
              </div>
            </div>
          </article>
        </div>
      </section>

      <section
        v-else-if="activeTab === 'desktop'"
        class="settings-view__panel settings-desktop-panel"
      >
        <DesktopPetList
          :pets="desktopPets"
          :selected-pet-id="draft.desktop.petId"
          :running-pet-id="runningDesktopPet?.id || ''"
          :enabled="
            Boolean(draft.desktop.enabled && draft.system.quickSwitchVisible)
          "
          :pending="pending"
          @detail="activeDesktopPetId = $event"
          @toggle-master="handleToggleMaster"
        />
      </section>

      <SystemSettings
        v-else-if="activeTab === 'system'"
        :settings="appSettings.system"
        :cli-targets="cliTargets"
        :plugins="plugins"
        :pending="pending"
        :save-settings="saveSettings"
        @quit-app="$emit('quit-app')"
        @uninstall-without-trace="$emit('uninstall-without-trace')"
      />
    </div>
    <DesktopPetDetail
      v-if="activeTab === 'desktop' && activeDesktopPetId && selectedDesktopPet"
      :pets="desktopPets"
      :pet="selectedDesktopPet"
      :running-pet-id="runningDesktopPet?.id || ''"
      :running="
        draft.desktop.enabled &&
        draft.system.quickSwitchVisible &&
        draft.desktop.petId === selectedDesktopPet.id
      "
      :pending="pending"
      @close="activeDesktopPetId = ''"
      @select="activeDesktopPetId = $event"
      @start="startDesktopPet"
      @stop="stopDesktopPet"
    />
    <TranslationConfigModal
      v-if="showTranslationConfigModal"
      v-model="draft.agents.translation"
      :service-mode="true"
      :providers="providers"
      :codex-accounts="codexAccounts"
      :runtime-models="runtimeModels"
      @save="saveTranslationChanges"
      @close="showTranslationConfigModal = false"
    />
    <TranslationHistoryModal
      v-if="showTranslationHistoryModal"
      @close="showTranslationHistoryModal = false"
    />
  </section>
</template>

<script setup>
import ThemeSlot from "@/components/ThemeSlot.vue"
import { computed, nextTick, onMounted, reactive, ref, watch } from "vue"

import {
  ChevronRight,
  Clock,
  Cloud,
  Download,
  DownloadCloud,
  ExternalLink,
  Eye,
  FolderOpen,
  HardDrive,
  Languages,
  Monitor,
  Puzzle,
  RefreshCw,
  RotateCcw,
  Settings,
  Terminal,
  Upload,
  UploadCloud
} from "lucide-vue-next"
import { systemApi } from "@/api"
import BaseModal from "@/components/BaseModal.vue"
import {
  desktopPets,
  getDesktopPet,
  refreshCustomDesktopPets
} from "@/constants/desktop-pets"
import SystemSettings from "@/features/settings/components/SystemSettings.vue"
import ScreenshotExtension from "@/features/settings/components/ScreenshotExtension.vue"
import LocalModelExtension from "@/features/settings/components/LocalModelExtension.vue"
import AssistantExtension from "@/features/settings/components/AssistantExtension.vue"
import DesktopPetList from "@/features/settings/components/DesktopPetList.vue"
import DesktopPetDetail from "@/features/settings/components/DesktopPetDetail.vue"
import AntigravityCliSettings from "@/features/settings/components/AntigravityCliSettings.vue"
import WorkBuddySettingsSection from "@/features/settings/components/WorkBuddySettingsSection.vue"
import TranslationConfigModal from "./components/TranslationConfigModal.vue"
import TranslationHistoryModal from "./components/TranslationHistoryModal.vue"

const props = defineProps({
  assistantRequest: { type: Number, default: 0 },
  appSettings: {
    type: Object,
    required: true
  },
  antigravityConfigDirectories: { type: Array, default: () => [] },
  providers: { type: Array, default: () => [] },
  codexAccounts: { type: Array, default: () => [] },
  runtimeModels: { type: Array, default: () => [] },
  serviceProviders: { type: Object, default: () => ({}) },
  assistantCatalog: { type: Object, default: null },
  cliTargets: {
    type: Array,
    required: true
  },
  plugins: {
    type: Array,
    default: () => []
  },
  localBackups: {
    type: Array,
    default: () => []
  },
  localBackupDirectory: {
    type: String,
    default: ""
  },
  pending: {
    type: Boolean,
    required: true
  },
  saveSettings: {
    type: Function,
    required: true
  }
})

const emit = defineEmits([
  "check-update",
  "open-path",
  "export-data",
  "restore-data",
  "local-backup-now",
  "local-backups-refresh",
  "local-backup-restore",
  "quit-app",
  "push-cloud-data",
  "inspect-cloud-data",
  "pull-cloud-data",
  "uninstall-without-trace"
])

const activeTab = ref("directories")
const activeAgent = ref("")
const activeDataSettings = ref("")
const showTranslationConfigModal = ref(false)
const showTranslationHistoryModal = ref(false)
// 浏览详情不改变待启动的桌宠，启动后再由已保存配置同步选择。
const activeDesktopPetId = ref("")

// 两个 WebDAV 服务保留独立配置，避免切换同步目标时覆盖凭据。
const cloudSyncItems = [
  {
    settingKey: "cloudSync",
    provider: "jianguoyun",
    label: "坚果云",
    accountLabel: "坚果云账号",
    defaultUrl: "https://dav.jianguoyun.com/dav/AI-Manager"
  },
  {
    settingKey: "koofrSync",
    provider: "koofr",
    label: "Koofr",
    accountLabel: "Koofr 账号",
    defaultUrl: "https://app.koofr.net/dav/Koofr/AI-Manager"
  }
]
const activeCloudSettings = computed(() =>
  cloudSyncItems.find((item) => item.settingKey === activeDataSettings.value)
)
// 按时间倒序排列本地备份，首页仅前置展示最近 3 份，降低新手选择负担。
const sortedLocalBackups = computed(() =>
  [...props.localBackups].sort(
    (left, right) => Number(right.createdAt || 0) - Number(left.createdAt || 0)
  )
)
const recentLocalBackups = computed(() => sortedLocalBackups.value.slice(0, 3))
const latestBackupTime = computed(
  () =>
    Number(draft.localBackup.lastBackupAt || 0) ||
    Number(sortedLocalBackups.value[0]?.createdAt || 0)
)

const draft = reactive({
  desktop: { enabled: false, petId: "" },
  agents: {
    assistant: {
      enabled: true,
      targetId: "",
      model: "",
      protocol: "auto",
      shortcut: "Ctrl+Alt+Space"
    },
    translation: {
      enabled: false,
      targetId: "",
      model: "",
      sourceLanguage: "auto",
      targetLanguage: "简体中文",
      shortcut: "Ctrl+Alt+T",
      clipboardShortcut: "Ctrl+Alt+Shift+T"
    }
  },
  dataPath: "",
  antigravityCliPath: "",
  cliConfigPaths: {
    claude: "",
    codex: ""
    // 当前版本暂不启用 Gemini。
    // gemini: ""
  },
  cloudSync: {
    provider: "jianguoyun",
    webdavUrl: "",
    username: "",
    password: "",
    fileName: "",
    lastUpdatedAt: 0
  },
  koofrSync: {
    provider: "koofr",
    webdavUrl: "",
    username: "",
    password: "",
    fileName: "",
    lastUpdatedAt: 0
  },
  localBackup: {
    enabled: true,
    intervalMinutes: 60,
    maxCount: 20,
    lastBackupAt: 0
  },
  system: { quickSwitchVisible: true }
})

// 记录已落盘值和正在保存的字段，避免较早的响应覆盖后续操作或其他输入草稿。
const savedFields = new Map()
const pendingFields = new Map()

function settingFields(value, path = []) {
  return Object.entries(value).flatMap(([key, item]) => {
    const fieldPath = [...path, key]
    return item && typeof item === "object"
      ? settingFields(item, fieldPath)
      : [[fieldPath, item]]
  })
}

async function saveChanges(patch) {
  const fields = settingFields(patch)
  if (
    fields.every(
      ([path, value]) =>
        !pendingFields.has(path.join(".")) &&
        savedFields.get(path.join(".")) === value
    )
  )
    return true
  const request = Symbol()
  for (const [path, value] of fields) {
    const target = path.slice(0, -1).reduce((item, key) => item[key], draft)
    target[path.at(-1)] = value
    pendingFields.set(path.join("."), request)
  }
  const success = await props.saveSettings(patch)
  await nextTick()
  for (const [path, value] of fields) {
    const key = path.join(".")
    if (pendingFields.get(key) !== request) continue
    pendingFields.delete(key)
    const target = path.slice(0, -1).reduce((item, part) => item[part], draft)
    // 成功时采用后端规范化后的值，失败时恢复已保存值；保留保存期间继续输入的内容。
    if (target[path.at(-1)] === value)
      target[path.at(-1)] = savedFields.get(key)
  }
  return success
}

const cliNames = {
  claude: "Claude",
  codex: "Codex"
  // 当前版本暂不启用 Gemini。
  // gemini: "Gemini"
}

const tabs = [
  {
    id: "directories",
    label: "目录",
    icon: FolderOpen
  },
  {
    id: "data",
    label: "数据管理",
    icon: Download
  },
  {
    id: "system",
    label: "系统设置",
    icon: Settings
  },
  { id: "desktop", label: "桌面管理", icon: Monitor },
  { id: "agents", label: "功能扩展", icon: Puzzle }
]

// 当前选择直接驱动全部动作预览，不影响已保存的桌宠配置。
const selectedDesktopPet = computed(() =>
  getDesktopPet(activeDesktopPetId.value || draft.desktop.petId)
)
// 运行状态只读取已保存且可见的桌宠，避免把草稿选择显示为正在运行。
const runningDesktopPet = computed(() =>
  props.appSettings.desktop?.enabled &&
  props.appSettings.system?.quickSwitchVisible !== false
    ? getDesktopPet(props.appSettings.desktop.petId)
    : null
)

function startDesktopPet(pet) {
  if (props.pending || !pet) return
  // 立即启动只更新桌宠和悬浮窗，沿用其他已保存配置。
  saveChanges({
    desktop: { enabled: true, petId: pet.id },
    system: { quickSwitchVisible: true }
  })
}

function stopDesktopPet() {
  if (props.pending) return
  // 停止时保留上次启动的桌宠和悬浮窗显示设置。
  saveChanges({
    desktop: { enabled: false }
  })
}

function handleToggleMaster(val) {
  if (props.pending) return
  if (val) {
    // 总开关启动时沿用上次保存的桌宠，没有记录时由 getDesktopPet 回退到第一只。
    const petToStart = getDesktopPet(draft.desktop.petId)
    startDesktopPet(petToStart)
  } else {
    stopDesktopPet()
  }
}

// 路径卡片直接绑定现有草稿，检测信息仍由 CLI 状态提供。
const directoryItems = computed(() => [
  {
    id: "dataPath",
    title: "Data 目录",
    icon: HardDrive,
    description: "应用工作区和本地数据的存放位置。",
    paths: draft,
    defaultPath: props.appSettings.defaultDataPath || ""
  },
  ...Object.entries(cliNames).map(([id, name]) => {
    const detected = props.cliTargets.find((item) => item.id === id)
    return {
      id,
      title: `${name} 配置目录`,
      icon: Terminal,
      description: detected?.version
        ? `版本 ${detected.version}`
        : "保存后重新检测 CLI、Skill 和会话索引。",
      paths: draft.cliConfigPaths,
      defaultPath: props.appSettings.defaultCliConfigPaths?.[id] || "",
      installed: Boolean(detected?.installed),
      detectedPath: detected?.configPath || "",
      skillsPath: detected?.skillsPath || ""
    }
  })
])

function syncDraft() {
  const nextDraft = {
    desktop: {},
    agents: {},
    cliConfigPaths: {},
    cloudSync: {},
    koofrSync: {},
    localBackup: {},
    system: {}
  }
  // 关闭只停用桌宠，不清除上次选择；旧素材不存在时选择第一只。
  nextDraft.desktop.enabled = Boolean(props.appSettings.desktop?.enabled)
  nextDraft.desktop.petId =
    getDesktopPet(props.appSettings.desktop?.petId)?.id || ""
  // 保存后的全局配置驱动划词入口；未保存的编辑仅留在设置草稿中。
  nextDraft.agents.translation = {
    enabled: false,
    targetId: "",
    model: "",
    sourceLanguage: "auto",
    targetLanguage: "简体中文",
    shortcut: "Ctrl+Alt+T",
    clipboardShortcut: "Ctrl+Alt+Shift+T",
    ...props.appSettings.agents?.translation
  }
  nextDraft.agents.assistant = {
    enabled: true,
    targetId: "",
    model: "",
    protocol: "auto",
    shortcut: "Ctrl+Alt+Space",
    ...props.appSettings.agents?.assistant
  }
  nextDraft.dataPath = props.appSettings.dataPath || ""
  nextDraft.antigravityCliPath = props.appSettings.antigravityCliPath || ""
  nextDraft.cliConfigPaths.claude =
    props.appSettings.cliConfigPaths?.claude || ""
  nextDraft.cliConfigPaths.codex = props.appSettings.cliConfigPaths?.codex || ""
  // 当前版本暂不启用 Gemini。
  // draft.cliConfigPaths.gemini = props.appSettings.cliConfigPaths?.gemini || ""
  for (const syncItem of cloudSyncItems) {
    const source = props.appSettings[syncItem.settingKey] || {}
    const target = nextDraft[syncItem.settingKey]

    target.provider = syncItem.provider
    target.webdavUrl = source.webdavUrl || syncItem.defaultUrl
    target.username = source.username || ""
    target.password = source.password || ""
    target.fileName = source.fileName || "ai-manager.aimbackup"
    target.lastUpdatedAt = Number(source.lastUpdatedAt || 0)
  }
  nextDraft.localBackup.enabled =
    props.appSettings.localBackup?.enabled !== false
  nextDraft.localBackup.intervalMinutes = Number(
    props.appSettings.localBackup?.intervalMinutes || 60
  )
  nextDraft.localBackup.maxCount = Number(
    props.appSettings.localBackup?.maxCount || 20
  )
  nextDraft.localBackup.lastBackupAt = Number(
    props.appSettings.localBackup?.lastBackupAt || 0
  )
  nextDraft.system.quickSwitchVisible =
    props.appSettings.system?.quickSwitchVisible !== false
  for (const [path, value] of settingFields(nextDraft)) {
    const key = path.join(".")
    const target = path.slice(0, -1).reduce((item, part) => item[part], draft)
    if (
      !pendingFields.has(key) &&
      (!savedFields.has(key) || target[path.at(-1)] === savedFields.get(key))
    ) {
      target[path.at(-1)] = value
    }
    savedFields.set(key, value)
  }
}

async function selectDirectory(key, currentPath) {
  const selectedPath = await systemApi.selectDirectory({
    title: "选择目录",
    defaultPath: currentPath || props.appSettings.dataPath
  })

  if (!selectedPath) {
    return
  }

  saveDirectoryPath(key, selectedPath)
}

function saveDirectoryPath(key, path) {
  // 目录输入、选择和恢复默认共用原有保存与回填流程。
  return saveChanges(
    key === "dataPath"
      ? { dataPath: path }
      : { cliConfigPaths: { [key]: path } }
  )
}

function toggleTranslationAgent() {
  draft.agents.translation.enabled = !draft.agents.translation.enabled
  saveChanges({
    agents: { translation: { enabled: draft.agents.translation.enabled } }
  })
}

function toggleLocalBackup() {
  // 开关与原有自动保存流程使用同一份草稿。
  draft.localBackup.enabled = !draft.localBackup.enabled
  saveChanges({ localBackup: { enabled: draft.localBackup.enabled } })
}

watch(
  () => props.assistantRequest,
  (value) => {
    if (value) activeTab.value = "agents"
  },
  { immediate: true }
)

function saveTranslationChanges(changes) {
  saveChanges({ agents: { translation: changes } })
}

function isCloudConfigured(syncItem) {
  const cloudSync = draft[syncItem.settingKey]
  return Boolean(
    cloudSync?.webdavUrl &&
    cloudSync?.username &&
    cloudSync?.password &&
    cloudSync?.fileName
  )
}

function emitCloudSync(eventName, syncItem) {
  const cloudSync = draft[syncItem.settingKey]

  if (!isCloudConfigured(syncItem)) {
    activeDataSettings.value = syncItem.settingKey
    return
  }

  emit(eventName, {
    provider: cloudSync.provider,
    webdavUrl: cloudSync.webdavUrl,
    username: cloudSync.username,
    password: cloudSync.password,
    fileName: cloudSync.fileName,
    lastUpdatedAt: cloudSync.lastUpdatedAt
  })
}

function formatFriendlyBackupTime(value) {
  const timestamp = Number(value || 0)
  if (!timestamp) return "尚未备份"
  const date = new Date(timestamp)
  const now = new Date()
  const timeText = new Intl.DateTimeFormat("zh-CN", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false
  }).format(date)
  const startOfToday = new Date(
    now.getFullYear(),
    now.getMonth(),
    now.getDate()
  ).getTime()
  const startOfDate = new Date(
    date.getFullYear(),
    date.getMonth(),
    date.getDate()
  ).getTime()
  const dayDiff = Math.round((startOfToday - startOfDate) / 86400000)
  if (dayDiff === 0) return `今天 ${timeText}`
  if (dayDiff === 1) return `昨天 ${timeText}`
  if (date.getFullYear() === now.getFullYear()) {
    return `${date.getMonth() + 1}月${date.getDate()}日 ${timeText}`
  }
  return formatBackupTime(timestamp)
}

function formatBackupTime(value) {
  const timestamp = Number(value || 0)

  if (!timestamp) {
    return "尚未备份"
  }

  return new Intl.DateTimeFormat("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit"
  }).format(new Date(timestamp))
}

function formatBackupSize(value) {
  const size = Number(value || 0)

  if (size < 1024) {
    return `${size} B`
  }

  if (size < 1024 * 1024) {
    return `${(size / 1024).toFixed(1)} KB`
  }

  return `${(size / 1024 / 1024).toFixed(1)} MB`
}

watch(
  () => props.appSettings,
  () => {
    syncDraft()
  },
  { deep: true, immediate: true }
)

onMounted(() => {
  refreshCustomDesktopPets()
    .then(() => {
      syncDraft()
    })
    .catch(() => {
      // 外部目录不可用时保持内置桌宠列表正常展示。
    })
})
</script>

<style scoped lang="less">
.settings-view {
  .settings-desktop-panel {
    display: flex;
    flex-direction: column;
  }
  display: flex;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  gap: 12px;
  overflow: hidden;
  color: var(--color-text);
  font-size: var(--font-size-base);

  &__header,
  &__panel {
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
  }

  &__header {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 16px 18px;
  }

  &__header p {
    margin: 0 0 5px;
    color: var(--color-text-soft);
    font-size: var(--font-size-xs);
    letter-spacing: 0.12em;
    text-transform: uppercase;
  }

  &__header h1 {
    margin: 0;
    font-size: var(--font-size-xl);
    line-height: 1.2;
  }

  &__header-actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
  }

  &__tabs {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    padding: 4px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    .tab-label {
      font-size: var(--font-size-xs);
      line-height: 12px;
    }
  }

  &__tab {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 12px;
    border: 0;
    border-radius: 6px;
    background: transparent;
    color: var(--color-text-muted);
    cursor: pointer;
    font-size: var(--font-size-sm);

    // 先将行盒裁到大写字高～基线，再做 flex 居中，图标与文字共用同一个几何中心。
    .settings-btn-label {
      text-box: trim-both cap alphabetic;
    }
  }

  &__tab--active {
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }

  &__check-update,
  &__backup-directory button,
  &__backup-item button,
  .settings-data-actions button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 32px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel-soft);
    color: var(--color-primary);
    cursor: pointer;
    font-size: var(--font-size-sm);

    .settings-btn-label {
      text-box: trim-both cap alphabetic;
    }
  }

  &__check-update {
    .text {
      font-size: var(--font-size-sm);
      line-height: 14px;
    }

    .settings-btn-label {
      text-box: trim-both cap alphabetic;
    }
  }

  .settings-data-actions button:disabled,
  &__backup-directory button:disabled,
  &__backup-item button:disabled {
    cursor: not-allowed;
    opacity: 0.56;
  }

  &__panel {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 16px;
  }

  &__content {
    display: flex;
    flex: 1;
    min-height: 0;
    flex-direction: column;
    gap: 12px;
    overflow-x: hidden;
    overflow-y: auto;
    padding-right: 4px;
  }

  &__field {
    display: flex;
    flex-direction: column;
    gap: 7px;
  }

  &__field > span:not([data-emphasis]) {
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    letter-spacing: 0.08em;
    text-transform: uppercase;
  }

  &__field input {
    min-width: 0;
    height: 32px;
    padding: 0 10px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-text);
    font-size: var(--font-size-sm);
  }

  &__warning {
    margin: 0;
    padding: 9px 11px;
    border: 1px solid var(--color-warning-line);
    border-radius: 8px;
    background: var(--color-warning-soft);
    color: var(--color-warning);
    font-size: var(--font-size-sm);
  }

  .settings-data-modal {
    :deep(.base-modal__panel) {
      width: min(680px, 100%);
    }

    .settings-data-details {
      display: flex;
      flex-direction: column;
      gap: 14px;
      overflow: auto;

      .settings-data-fields {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 12px;
      }

      .settings-data-actions {
        display: flex;
        justify-content: flex-end;
      }
    }
  }

  &__backup-directory {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
  }

  &__backup-directory span:not([data-emphasis]) {
    min-width: 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    line-height: 1.5;
    word-break: break-all;
  }

  &__backup-directory button,
  &__backup-item button {
    flex: none;
    padding: 0 10px;
  }

  &__backup-list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 260px;
    overflow-y: auto;
    padding-right: 4px;
  }

  &__backup-empty {
    padding: 10px;
    border: 1px dashed var(--color-line);
    border-radius: 8px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    text-align: center;
  }

  &__backup-item {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 10px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
  }

  &__backup-item div {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 4px;
  }

  &__backup-item [data-emphasis] {
    overflow: hidden;
    font-size: var(--font-size-sm);
    line-height: 1.35;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__backup-item span:not([data-emphasis]) {
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    line-height: 1.45;
  }

  .settings-feature-panel {
    flex: none;

    .settings-feature-list {
      display: flex;
      flex-direction: column;
      gap: 24px;

      .settings-feature-card {
        display: flex;
        align-items: center;
        justify-content: space-between;
        padding: 22px 28px;
        border: 1px solid var(--color-line);
        border-radius: 16px;
        background: var(--color-panel);
        box-shadow: 0 1px 3px rgba(0, 0, 0, 0.03);
        transition:
          box-shadow 0.2s ease,
          transform 0.2s ease;

        &:hover {
          box-shadow: 0 6px 20px rgba(0, 0, 0, 0.06);
        }

        &[role="button"] {
          cursor: pointer;

          &:hover {
            transform: translateY(-1px);
          }
        }

        &:focus-visible {
          outline: 2px solid #2563eb;
          outline-offset: 2px;
        }

        &.settings-directory-card {
          align-items: stretch;
          flex-direction: column;
          gap: 12px;
          padding: 18px 24px;

          .settings-directory-heading {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 12px;

            .settings-directory-status {
              flex: none;
              padding: 4px 8px;
              border-radius: 999px;
              background: var(--color-panel-soft);
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);

              &.settings-directory-detected {
                background: var(--color-success-soft);
                color: var(--color-success);
              }
            }
          }

          .settings-view__field {
            .settings-directory-label {
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
            }

            .settings-directory-path-row {
              display: flex;
              align-items: center;
              gap: 10px;

              .settings-directory-input {
                min-width: 0;
                flex: 1;
              }
            }
          }

          .settings-directory-meta {
            display: flex;
            flex-direction: column;
            gap: 4px;
            margin: 0;
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);

            .settings-directory-meta-row {
              display: flex;
              align-items: baseline;
              gap: 10px;

              .settings-directory-meta-label {
                flex: none;
              }

              .settings-directory-meta-value {
                min-width: 0;
                margin: 0;
                overflow-wrap: anywhere;
              }
            }
          }
        }

        .settings-feature-main {
          display: flex;
          align-items: center;
          gap: 18px;
          min-width: 0;
          flex: 1;

          .settings-feature-icon {
            display: flex;
            width: 52px;
            height: 52px;
            flex: none;
            align-items: center;
            justify-content: center;
            border-radius: 14px;
            background: #eff6ff;
            color: #2563eb;
          }

          .settings-feature-copy {
            display: flex;
            min-width: 0;
            flex-direction: column;
            gap: 4px;

            .settings-feature-title {
              margin: 0;
              font-size: 18px;
              color: var(--color-text);
              letter-spacing: -0.01em;
            }

            .settings-feature-description {
              margin: 0;
              color: var(--color-text-muted);
              font-size: 13px;
              line-height: 1.5;
            }
          }
        }

        .settings-feature-divider {
          width: 1px;
          height: 54px;
          flex-shrink: 0;
          margin: 0 32px;
          background: var(--color-line);
        }

        .settings-feature-actions {
          display: flex;
          align-items: center;
          gap: 16px;
          flex: none;

          .settings-feature-switch-row {
            display: flex;
            align-items: center;
            gap: 10px;

            .settings-feature-switch {
              position: relative;
              width: 44px;
              height: 24px;
              flex-shrink: 0;
              border: none;
              border-radius: 12px;
              background: #cbd5e1;
              cursor: pointer;
              padding: 2px;
              transition: background 0.2s ease;

              &:disabled {
                opacity: 0.6;
                cursor: not-allowed;
              }

              &.settings-feature-switch-active {
                background: #2563eb;

                .settings-feature-switch-thumb {
                  transform: translateX(20px);
                }
              }

              .settings-feature-switch-thumb {
                display: block;
                width: 20px;
                height: 20px;
                border-radius: 50%;
                background: #ffffff;
                box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
                transition: transform 0.2s ease;
              }
            }
          }

          .settings-feature-buttons {
            display: flex;
            align-items: center;
            gap: 10px;

            .settings-feature-btn {
              display: inline-flex;
              align-items: center;
              gap: 6px;
              justify-content: center;
              // 固定 32px 高度与同行路径输入框及设置页其他按钮对齐。
              height: 32px;
              padding: 0 12px;
              border: 1px solid var(--color-line);
              border-radius: 8px;
              background: var(--color-panel);
              color: var(--color-text);
              font-size: 13px;
              white-space: nowrap;
              cursor: pointer;
              transition:
                background 0.15s ease,
                border-color 0.15s ease;

              .settings-btn-label {
                line-height: 1;
              }

              &:not(:disabled):hover {
                background: var(--color-panel-soft);
                border-color: var(--color-line-strong);
              }

              &:disabled {
                cursor: not-allowed;
                opacity: 0.56;
              }
            }
          }
        }
      }
    }
  }

  .settings-data-panel {
    display: flex;
    flex-direction: column;
    gap: 16px;
    .settings-data-copy {
      display: flex;
      min-width: 0;
      flex: 1;
      flex-direction: column;
      gap: 4px;
    }
    .settings-data-title {
      margin: 0;
      color: var(--color-text);
      font-size: var(--font-size-lg);
    }
    .settings-data-desc {
      margin: 0;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
      line-height: 1.5;
    }
    .settings-data-btn {
      display: inline-flex;
      height: 34px;
      flex: none;
      align-items: center;
      justify-content: center;
      gap: 6px;
      padding: 0 13px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-text);
      cursor: pointer;
      font-size: var(--font-size-sm);
      white-space: nowrap;
      &:not(:disabled):hover {
        border-color: var(--color-line-strong);
        background: var(--color-panel-soft);
      }
      &:disabled {
        cursor: not-allowed;
        opacity: 0.55;
      }
      &.settings-data-btn-primary {
        border-color: var(--color-primary-solid);
        background: var(--color-primary-solid);
        color: #fff;
        &:not(:disabled):hover {
          border-color: var(--color-primary);
          background: var(--color-primary);
        }
      }
      &.settings-data-btn-soft {
        border-color: var(--color-primary);
        background: var(--color-primary-soft);
        color: var(--color-primary);
        &:not(:disabled):hover {
          background: color-mix(
            in srgb,
            var(--color-primary-soft),
            var(--color-primary) 12%
          );
        }
      }
    }
    .settings-data-quick-grid {
      display: grid;
      grid-template-columns: minmax(0, 1fr) minmax(0, 1.35fr);
      gap: 16px;
      align-items: stretch;
      .settings-data-card {
        display: flex;
        min-width: 0;
        flex-direction: column;
        gap: 14px;
        padding: 20px 22px;
        border: 1px solid var(--color-line);
        border-radius: 14px;
        background: var(--color-panel);
        .settings-data-card-head {
          display: flex;
          align-items: center;
          gap: 14px;
          .settings-data-icon {
            display: flex;
            width: 44px;
            height: 44px;
            flex: none;
            align-items: center;
            justify-content: center;
            border-radius: 12px;
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }
        }
        .settings-data-status {
          display: flex;
          align-items: center;
          gap: 6px;
          margin: 0;
          padding: 9px 12px;
          border: 1px solid var(--color-line);
          border-radius: 9px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
          :deep(svg) {
            flex: none;
            color: var(--color-primary);
          }
        }
        .settings-data-card-actions {
          display: flex;
          flex-wrap: wrap;
          gap: 10px;
          margin-top: auto;
        }
        .settings-data-recent-list {
          display: flex;
          flex-direction: column;
          gap: 8px;
          .settings-data-recent-item {
            display: flex;
            min-width: 0;
            align-items: center;
            justify-content: space-between;
            gap: 12px;
            padding: 10px 12px;
            border: 1px solid var(--color-line);
            border-radius: 10px;
            background: var(--color-panel-soft);
            .settings-data-recent-info {
              display: flex;
              min-width: 0;
              flex: 1;
              flex-direction: column;
              gap: 2px;
              .settings-data-recent-title {
                display: flex;
                align-items: center;
                gap: 6px;
                color: var(--color-text);
                font-size: var(--font-size-sm);
                .settings-data-recent-badge {
                  padding: 1px 6px;
                  border-radius: 999px;
                  background: var(--color-primary-solid);
                  color: #fff;
                  font-size: var(--font-size-xs);
                }
              }
              .settings-data-recent-meta {
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
              }
            }
          }
        }
        .settings-data-empty {
          margin: 0;
          padding: 14px;
          border: 1px dashed var(--color-line);
          border-radius: 10px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
          text-align: center;
        }
        .settings-data-restore-foot {
          display: flex;
          align-items: center;
          justify-content: space-between;
          gap: 10px;
          margin-top: auto;
          padding-top: 2px;
          .settings-data-foot-meta {
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
          }
          .settings-data-foot-actions {
            display: flex;
            align-items: center;
            gap: 12px;
            .settings-data-link {
              padding: 0;
              border: 0;
              background: transparent;
              color: var(--color-primary);
              cursor: pointer;
              font-size: var(--font-size-xs);
              white-space: nowrap;
              &:disabled {
                cursor: not-allowed;
                opacity: 0.5;
              }
            }
          }
        }
      }
    }
    .settings-data-strip {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 16px;
      padding: 15px 18px;
      border: 1px solid var(--color-line);
      border-radius: 12px;
      background: var(--color-panel);
      .settings-data-strip-main {
        display: flex;
        min-width: 0;
        flex: 1;
        align-items: center;
        gap: 14px;
        .settings-data-strip-icon {
          display: flex;
          width: 38px;
          height: 38px;
          flex: none;
          align-items: center;
          justify-content: center;
          border-radius: 10px;
          background: var(--color-panel-soft);
          color: var(--color-primary);
        }
        .settings-data-strip-title {
          margin: 0;
          color: var(--color-text);
          font-size: var(--font-size-base);
        }
        .settings-data-cloud-heading {
          display: flex;
          align-items: center;
          gap: 8px;
          .settings-data-cloud-tag {
            padding: 1px 7px;
            border-radius: 999px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
            &.settings-data-cloud-tag-ready {
              background: var(--color-success-soft);
              color: var(--color-success);
            }
          }
        }
      }
      .settings-data-strip-actions {
        display: flex;
        flex: none;
        align-items: center;
        gap: 8px;
        .settings-data-switch {
          position: relative;
          width: 44px;
          height: 24px;
          flex: none;
          padding: 2px;
          border: 0;
          border-radius: 12px;
          background: #cbd5e1;
          cursor: pointer;
          transition: background 0.2s ease;
          &:disabled {
            opacity: 0.6;
            cursor: not-allowed;
          }
          &.settings-data-switch-active {
            background: var(--color-primary-solid);
            .settings-data-switch-thumb {
              transform: translateX(20px);
            }
          }
          .settings-data-switch-thumb {
            display: block;
            width: 20px;
            height: 20px;
            border-radius: 50%;
            background: #ffffff;
            box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
            transition: transform 0.2s ease;
          }
        }
      }
    }
    .settings-data-cloud {
      display: flex;
      flex-direction: column;
      gap: 10px;
      .settings-data-section-head {
        display: flex;
        align-items: baseline;
        gap: 10px;
        padding: 2px 2px 0;
        .settings-data-section-title {
          margin: 0;
          color: var(--color-text);
          font-size: var(--font-size-base);
        }
      }
      .settings-data-cloud-list {
        display: flex;
        flex-direction: column;
        gap: 10px;
      }
    }
  }
}
</style>
