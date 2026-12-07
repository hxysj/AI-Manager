<template>
  <QuickSwitchPanel
    v-if="isQuickSwitchPanel"
    :state="state"
    :ready="quickSwitchReady"
  />

  <section
    v-else-if="isToolWindow"
    class="tool-window"
    :class="{ 'assistant-tool-window': queryTool === 'assistant' }"
  >
    <AssistantView
      v-if="quickSwitchReady && queryTool === 'assistant'"
      standalone
      :providers="(state.assistantCatalog || state).providers"
      :codex-accounts="(state.assistantCatalog || state).codexAccounts"
      :runtime-models="(state.assistantCatalog || state).runtimeModels"
      @vue:mounted="markToolWindowReady"
    />
    <ToolsView
      v-else-if="quickSwitchReady"
      standalone
      :tool-request="toolRequest"
      :cli-targets="state.cliTargets"
      :service-providers="state.serviceProviders"
      :providers="state.providers"
      :codex-accounts="state.codexAccounts"
      :repos="state.repos"
      :runtime-models="state.runtimeModels"
      :runtime-profiles="state.runtimeProfiles"
      :theme-mode="themeMode"
      @add-repo="showAddRepo = true"
      @ready="markToolWindowReady"
      @show-main="openMainFromTool"
      @tool-request-handled="toolRequest = null"
      @toggle-theme="toggleTheme"
    />
    <AddRepoModal
      v-if="showAddRepo"
      @close="showAddRepo = false"
      @submit="addRepo"
    />
    <GlobalLoading />
  </section>

  <div
    v-else
    :data-active-view="activeView"
    :class="[
      'app-shell',
      {
        'app-shell--tool-workspace':
          toolWorkspaceActive || activeView === 'assistant'
      }
    ]"
  >
    <AppSidebar
      v-if="!toolWorkspaceActive && activeView !== 'assistant'"
      :active-view="activeView"
      :collapsed="sidebarCollapsed"
      :nav-items="navItems"
      :theme-mode="themeMode"
      @toggle="sidebarCollapsed = !sidebarCollapsed"
      @toggle-theme="toggleTheme"
      @select-view="activeView = $event"
      @title-click="handleSidebarTitleClick"
      @open-assistant="activeView = 'assistant'"
    />

    <main class="app-shell__main">
      <section
        :class="[
          'app-shell__content',
          { 'app-shell__content--locked': activeView === 'settings' }
        ]"
      >
        <SkillsView
          v-if="activeView === 'skills'"
          :cli-targets="state.cliTargets"
          :paths="state.paths"
          :skill-groups="state.skillGroups"
          :skill-repositories="state.skillRepositories"
          :skill-trash-items="skillTrashItems"
          :skills="state.skills"
          @add-skill-repository="addSkillRepository"
          @batch-skill-action="batchSkillAction"
          @create-skill="showCreateSkill = true"
          @delete-skills="deleteSkills"
          @import-skills="importSkillsFromCli"
          @import-zip-skill="importSkillFromZip"
          @install-repository-skill="installSkillFromRepository"
          @install-skill="installSkill"
          @open-path="openPath"
          @open-usage="activeView = 'skill-usage'"
          @refresh="refreshState"
          @refresh-skill-repository="refreshSkillRepository"
          @remove-skill-repository="removeSkillRepository"
          @restore-skill-trash="restoreSkillTrash"
          @remove-skill-group-items="removeSkillGroupItems"
          @remove-skill-group="removeSkillGroup"
          @save-skill-group="saveSkillGroup"
          @select-skill="selectSkill"
          @set-skill-enabled="setSkillEnabled"
          @show-skill-trash="loadSkillTrash"
          @purge-skill-trash="purgeSkillTrash"
          @uninstall-skill="uninstallSkill"
        />

        <SkillUsageView
          v-else-if="activeView === 'skill-usage'"
          @back="activeView = 'skills'"
        />

        <SessionsView
          v-else-if="activeView === 'sessions'"
          :paths="state.paths"
          :sessions="state.sessions"
          @delete-session="deleteSession"
          @open-path="openPath"
          @refresh="refreshSessions"
        />

        <CalendarView
          v-else-if="activeView === 'calendar'"
          :assistant-settings="state.appSettings?.agents?.assistant"
          :providers="state.providers"
          :codex-accounts="state.codexAccounts"
          :runtime-models="state.runtimeModels"
        />

        <ServiceProviderCenter
          v-else-if="
            activeView === 'providers' &&
            state.serviceProviders?.backend === 'service'
          "
          :initial-state="state.serviceProviders"
          :runtime-config-schemas="state.runtimeConfigSchemas"
          :cli-targets="state.cliTargets"
          :login-state="state.codexLoginState"
        />

        <section
          v-else-if="activeView === 'providers'"
          class="legacy-providers"
        >
          <ProvidersView
            :cli-targets="state.cliTargets"
            :pending="pending"
            :codex-accounts="state.codexAccounts"
            :codex-login-state="state.codexLoginState"
            :claude-proxy-state="state.claudeProxyState"
            :codex-proxy-state="state.codexProxyState"
            :providers="state.providers"
            :usage="state.usage"
            :runtime-config-schemas="state.runtimeConfigSchemas"
            :runtime-models="state.runtimeModels"
            :runtime-provider-state="state.runtimeProviderState"
            :runtime-profiles="state.runtimeProfiles"
            @clear-runtime="clearRuntime"
            @claude-proxy-enable="enableClaudeProxy"
            @claude-proxy-disable="disableClaudeProxy"
            @claude-proxy-provider-add="addClaudeProxyProvider"
            @claude-proxy-provider-remove="removeClaudeProxyProvider"
            @claude-proxy-provider-activate="activateClaudeProxyProvider"
            @claude-provider-instance-launch="launchClaudeProviderInstance"
            @codex-official-login="startCodexOfficialLogin"
            @codex-auth-json-import="importCodexAuthJson"
            @codex-account-enable="enableCodexAccount"
            @codex-account-clear="clearCodexAccount"
            @codex-account-delete="deleteCodexAccount"
            @codex-account-refresh="refreshCodexAccount"
            @codex-account-disable="disableCodexAccount"
            @codex-account-restore="restoreCodexAccount"
            @codex-accounts-refresh="refreshCodexAccounts"
            @codex-account-proxy-save="updateCodexAccountProxy"
            @codex-proxy-enable="enableCodexProxy"
            @codex-proxy-disable="disableCodexProxy"
            @codex-proxy-provider-add="addCodexProxyProvider"
            @codex-proxy-provider-remove="removeCodexProxyProvider"
            @codex-proxy-provider-activate="activateCodexProxyProvider"
            @codex-proxy-account-model-save="saveCodexProxyAccountModel"
            @codex-provider-instance-launch="launchCodexProviderInstance"
            @cancel-codex-official-login="cancelCodexOfficialLogin"
            @delete-provider="deleteProvider"
            @save-model="saveRuntimeModel"
            @save-provider="saveProvider"
            @resolve-runtime-drift="resolveRuntimeDrift"
            @switch-runtime="switchRuntime"
          />
        </section>

        <UsageView
          v-else-if="activeView === 'usage'"
          :usage="state.usage"
          :provider-backend="state.serviceProviders?.backend"
        />

        <RulesView
          v-else-if="activeView === 'rules'"
          :cli-targets="state.cliTargets"
          :pending="pending"
          :rules="state.rules"
          @delete-rule="deleteRule"
          @enable-rule="enableRule"
          @import-rule="importRule"
          @open-path="openPath"
          @resolve-import-conflict="resolveRuleImportConflict"
          @resolve-drift="resolveRuleDrift"
          @save-rule="saveRule"
          @toggle-rule="toggleRule"
        />

        <ToolsView
          v-else-if="activeView === 'tools'"
          :tool-request="toolRequest"
          :cli-targets="state.cliTargets"
          :service-providers="state.serviceProviders"
          :providers="state.providers"
          :codex-accounts="state.codexAccounts"
          :repos="state.repos"
          :runtime-models="state.runtimeModels"
          :runtime-profiles="state.runtimeProfiles"
          :theme-mode="themeMode"
          @add-repo="showAddRepo = true"
          @detail-change="toolWorkspaceActive = $event"
          @tool-request-handled="toolRequest = null"
          @toggle-theme="toggleTheme"
        />

        <AssistantView
          v-else-if="activeView === 'assistant'"
          :providers="(state.assistantCatalog || state).providers"
          :codex-accounts="(state.assistantCatalog || state).codexAccounts"
          :runtime-models="(state.assistantCatalog || state).runtimeModels"
          @back="activeView = lastMainView"
        />

        <SettingsView
          v-else-if="activeView === 'settings'"
          :app-settings="state.appSettings"
          :antigravity-config-directories="
            state.paths?.antigravityConfigDirectories
          "
          :cli-targets="state.cliTargets"
          :providers="state.providers"
          :codex-accounts="state.codexAccounts"
          :runtime-models="state.runtimeModels"
          :local-backup-directory="localBackupDirectory"
          :local-backups="localBackups"
          :pending="pending"
          :save-settings="saveSettings"
          :service-providers="state.serviceProviders"
          :assistant-catalog="state.assistantCatalog"
          :switch-provider-backend="switchProviderBackend"
          :assistant-request="assistantSettingsRequest"
          @export-data="exportDataBackup"
          @local-backup-now="createLocalBackup"
          @local-backup-restore="previewLocalBackupRestore"
          @local-backups-refresh="refreshLocalBackups"
          @inspect-cloud-data="inspectCloudBackup"
          @pull-cloud-data="pullCloudBackup"
          @push-cloud-data="pushCloudBackup"
          @check-update="checkForAppUpdates"
          @open-path="openPath"
          @quit-app="quitApp"
          @restore-data="restoreDataBackup"
          @uninstall-without-trace="uninstallWithoutTrace"
        />

        <LogsView
          v-else-if="activeView === 'logs'"
          :file-path="appLogPath"
          :logs="appLogs"
          :dates="appLogDates"
          :selected-date="appLogDate"
          :has-more="appLogHasMore"
          @clear="clearAppLogs"
          @refresh="loadAppLogs"
        />

        <section v-else class="app-shell__placeholder">
          <h1>{{ currentPlaceholder.title }}</h1>
          <p>{{ currentPlaceholder.description }}</p>
          <button
            class="status-button"
            type="button"
            @click="activeView = currentPlaceholder.backTo"
          >
            返回
            {{
              navItems.find((item) => item.id === currentPlaceholder.backTo)
                ?.label
            }}
          </button>
        </section>
      </section>
    </main>

    <SkillDrawer
      :cli-targets="state.cliTargets"
      :skill="selectedSkill"
      @close="selectedSkillName = ''"
      @install="installSkill"
      @uninstall="uninstallSkill"
      @repair="repairSkill"
      @open-path="openPath"
      @set-enabled="setSkillEnabled"
    />

    <CreateSkillModal
      v-if="showCreateSkill"
      @close="showCreateSkill = false"
      @submit="createSkill"
    />

    <ImportSkillsModal
      v-if="showImportSkills"
      :candidates="importCandidates"
      :loading="pending"
      @close="showImportSkills = false"
      @submit="confirmImportSkills"
    />

    <AddRepoModal
      v-if="showAddRepo"
      @close="showAddRepo = false"
      @submit="addRepo"
    />

    <DataRestorePreviewModal
      v-if="restorePreview"
      :preview="restorePreview"
      :description="restorePreviewDescription"
      :backup-label="restoreBackupLabel"
      :cloud="restoreSource?.type === 'cloud'"
      :loading="pending"
      @close="closeRestorePreview"
      @submit="confirmRestore"
    />

    <BaseModal
      v-if="cloudRestoreProgress"
      class="cloud-restore-progress"
      title="预览云端备份"
      @close="cancelCloudRestorePreview"
    >
      <p class="cloud-restore-stage" role="status">
        {{
          cloudRestoreProgress.canceling
            ? "正在取消预览…"
            : cloudRestoreProgress.stage === "comparing"
              ? "正在校验备份并比对本地数据…"
              : cloudRestoreProgress.stage === "downloading"
                ? "正在下载备份…"
                : "正在读取云端备份信息…"
        }}
      </p>
      <template v-if="cloudRestoreProgress.stage === 'downloading'">
        <progress
          class="cloud-restore-meter"
          aria-label="备份下载进度"
          :max="cloudRestoreProgress.total || 1"
          :value="
            cloudRestoreProgress.total
              ? cloudRestoreProgress.received
              : undefined
          "
        />
        <p class="cloud-restore-size">
          {{ formatBackupEntrySize(cloudRestoreProgress.received) }}
          <template v-if="cloudRestoreProgress.total">
            / {{ formatBackupEntrySize(cloudRestoreProgress.total) }}
          </template>
        </p>
      </template>
      <div class="cloud-restore-actions">
        <button
          class="cloud-restore-cancel"
          type="button"
          :disabled="
            cloudRestoreProgress.stage === 'starting' ||
            cloudRestoreProgress.canceling
          "
          @click="cancelCloudRestorePreview"
        >
          取消
        </button>
      </div>
    </BaseModal>

    <BaseModal
      v-if="cloudBackupView"
      title="云端备份内容"
      :description="cloudBackupDescription"
      @close="closeCloudBackupView"
    >
      <div class="cloud-backup-modal">
        <div class="cloud-backup-modal__summary">
          <span>文件 {{ cloudBackupView.backup.fileCount }} 个</span>
          <span>目录 {{ cloudBackupView.backup.directoryCount }} 个</span>
          <span>条目 {{ cloudBackupView.backup.entryCount }} 个</span>
        </div>

        <div class="cloud-backup-modal__body">
          <aside class="cloud-backup-modal__list">
            <button
              v-for="entry in cloudBackupView.backup.entries"
              :key="entry.path"
              :class="[
                'cloud-backup-modal__entry',
                {
                  'cloud-backup-modal__entry--active':
                    entry.path === selectedCloudBackupPath
                }
              ]"
              type="button"
              @click="selectedCloudBackupPath = entry.path"
            >
              <span data-emphasis>{{ entry.typeName }}</span>
              <span>{{ entry.path }}</span>
            </button>
          </aside>

          <section class="cloud-backup-modal__content">
            <div
              v-if="selectedCloudBackupEntry"
              class="cloud-backup-modal__head"
            >
              <div>
                <span data-emphasis>{{
                  selectedCloudBackupEntry.typeName
                }}</span>
                <span>{{ selectedCloudBackupEntry.path }}</span>
              </div>
              <small>{{
                formatBackupEntrySize(selectedCloudBackupEntry.size)
              }}</small>
            </div>
            <pre v-if="selectedCloudBackupEntry">{{
              selectedCloudBackupEntry.content || "空内容"
            }}</pre>
          </section>
        </div>
      </div>
    </BaseModal>

    <AppUpdateModal
      :dialog="updateDialog"
      @close="closeUpdateDialog"
      @download="downloadAppUpdate"
      @install="installAppUpdate"
    />

    <AppAnnouncementModal
      v-if="
        releaseAnnouncement &&
        !updateDialog.open &&
        !showCloseConfirm &&
        !pendingPairingRequest
      "
      :announcement="releaseAnnouncement"
      :saving="announcementSaving"
      @close="dismissReleaseAnnouncement"
    />

    <div v-if="showCloseConfirm" class="close-confirm">
      <div class="close-confirm__overlay"></div>
      <section class="close-confirm__panel" role="dialog" aria-modal="true">
        <header class="close-confirm__header">
          <div>
            <span>窗口操作</span>
            <h2>关闭应用</h2>
          </div>
          <button
            class="close-confirm__icon-button"
            type="button"
            aria-label="取消关闭"
            @click="submitCloseAction('cancel')"
          >
            <X :size="17" />
          </button>
        </header>

        <div class="close-confirm__body">
          <div class="close-confirm__mark">
            <Info :size="22" />
          </div>
          <div class="close-confirm__copy">
            <span data-emphasis>关闭按钮要执行什么操作？</span>
            <span>可以最小化到托盘继续运行，也可以直接关闭软件。</span>
          </div>
        </div>

        <footer class="close-confirm__footer">
          <label class="close-confirm__remember">
            <input v-model="closeRemember" type="checkbox" />
            <span>记住我的选择</span>
          </label>
          <div class="close-confirm__actions">
            <button
              class="close-confirm__button close-confirm__button--primary"
              type="button"
              @click="submitCloseAction('minimize')"
            >
              <Minus :size="15" />
              最小化到托盘
            </button>
            <button
              class="close-confirm__button"
              type="button"
              @click="submitCloseAction('quit')"
            >
              <Power :size="15" />
              直接关闭
            </button>
            <button
              class="close-confirm__button"
              type="button"
              @click="submitCloseAction('cancel')"
            >
              取消
            </button>
          </div>
        </footer>
      </section>
    </div>

    <SelectionTranslator
      :active-view="activeView"
      :settings="state.appSettings?.agents?.translation"
    />
    <LanShareGlobalPairModal
      v-if="pendingPairingRequest"
      :request="pendingPairingRequest"
      :loading="pairingLoading"
      @accept="handleGlobalPairingResponse(true)"
      @reject="handleGlobalPairingResponse(false)"
    />
    <GlobalLoading />
  </div>
</template>

<script setup>
import { setTheme as setNativeTheme } from "@tauri-apps/api/app"
import { isTauri } from "@tauri-apps/api/core"
import {
  computed,
  defineAsyncComponent,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  watch
} from "vue"
import {
  BarChart3,
  CalendarDays,
  Compass,
  Gauge,
  Info,
  Minus,
  Network,
  Power,
  Settings,
  ShieldCheck,
  Wrench,
  X
} from "lucide-vue-next"
import AppSidebar from "@/components/AppSidebar.vue"
import AppUpdateModal from "@/components/AppUpdateModal.vue"
import BaseModal from "@/components/BaseModal.vue"
import DataRestorePreviewModal from "@/components/DataRestorePreviewModal.vue"
import GlobalLoading from "@/components/GlobalLoading.vue"
import QuickSwitchPanel from "@/components/QuickSwitchPanel.vue"
import SelectionTranslator from "@/components/SelectionTranslator.vue"
import {
  accountApi,
  appApi,
  dataApi,
  lanShareApi,
  providerApi,
  proxyApi,
  repoApi,
  ruleApi,
  runtimeApi,
  sessionApi,
  settingsApi,
  skillApi,
  systemApi
} from "@/api"
import { useGlobalLoading } from "@/utils/global-loading"
import { createMessage } from "@/utils/message"
import { serviceProviderApi } from "@/api/modules/service-providers"

const AppAnnouncementModal = defineAsyncComponent(
  () => import("@/components/AppAnnouncementModal.vue")
)
const LanShareGlobalPairModal = defineAsyncComponent(
  () => import("@/features/lanShare/components/LanShareGlobalPairModal.vue")
)
const ProvidersView = defineAsyncComponent(
  () => import("@/features/providers/index.vue")
)
const ServiceProviderCenter = defineAsyncComponent(
  () => import("@/features/providers/components/ServiceProviderCenter.vue")
)
const ToolsView = defineAsyncComponent(
  () => import("@/features/tools/index.vue")
)
const CalendarView = defineAsyncComponent(
  () => import("@/features/calendar/index.vue")
)
const AssistantView = defineAsyncComponent(
  () => import("@/features/assistant/index.vue")
)
const AddRepoModal = defineAsyncComponent(
  () => import("@/features/repos/components/AddRepoModal.vue")
)
const RulesView = defineAsyncComponent(
  () => import("@/features/rules/index.vue")
)
const SessionsView = defineAsyncComponent(
  () => import("@/features/sessions/index.vue")
)
const SettingsView = defineAsyncComponent(
  () => import("@/features/settings/index.vue")
)
const SkillsView = defineAsyncComponent(
  () => import("@/features/skills/index.vue")
)
const SkillUsageView = defineAsyncComponent(
  () => import("@/features/skills/usage.vue")
)
const UsageView = defineAsyncComponent(
  () => import("@/features/usage/index.vue")
)
const LogsView = defineAsyncComponent(() => import("@/features/logs/index.vue"))
const CreateSkillModal = defineAsyncComponent(
  () => import("@/features/skills/components/CreateSkillModal.vue")
)
const ImportSkillsModal = defineAsyncComponent(
  () => import("@/features/skills/components/ImportSkillsModal.vue")
)
const SkillDrawer = defineAsyncComponent(
  () => import("@/features/skills/components/SkillDrawer.vue")
)

const baseNavItems = [
  { id: "calendar", label: "日历", icon: CalendarDays },
  { id: "providers", label: "服务商", icon: Network },
  { id: "usage", label: "用量统计", icon: BarChart3 },
  { id: "skills", label: "技能", icon: ShieldCheck },
  { id: "sessions", label: "会话", icon: Gauge },
  { id: "rules", label: "规则", icon: Compass },
  { id: "tools", label: "工具", icon: Wrench },
  { id: "settings", label: "设置", icon: Settings }
]

const themeStorageKey = "ai-manager-theme"

function readSavedTheme() {
  try {
    const savedTheme = window.localStorage.getItem(themeStorageKey)
    return savedTheme === "dark" ? "dark" : "light"
  } catch {
    return "light"
  }
}

function applyTheme(theme) {
  document.documentElement.dataset.theme = theme

  if (isTauri()) {
    setNativeTheme(theme).catch(showErrorMessage)
  }
}

const themeMode = ref(readSavedTheme())
applyTheme(themeMode.value)

const queryParams = new URLSearchParams(window.location.search)
const queryView = queryParams.get("view")
const isQuickSwitchPanel = queryParams.get("panel") === "quick-switch"
const isToolWindow = queryParams.get("panel") === "tool"
// 浮窗读到真实配置后再展示，避免桌宠模式先闪出默认信息卡。
const quickSwitchReady = ref(false)

const placeholderMap = {
  sessions: {
    title: "Session System",
    description: "当前视图已经接入 Session 聚合，请从侧边栏重新进入。",
    backTo: "providers"
  },
  workspace: {
    title: "Workspace 视图待扩展",
    description: "当前工作区路径已经由主进程管理，可在设置页配置相关目录。",
    backTo: "providers"
  },
  settings: {
    title: "Settings",
    description: "设置页已经接入。",
    backTo: "providers"
  }
}

const state = reactive({
  cliTargets: [],
  skills: [],
  skillGroups: [],
  skillRepositories: [],
  repos: [],
  sessions: [],
  usage: {},
  serviceProviders: {},
  assistantCatalog: null,
  codexAccounts: [],
  codexLoginState: null,
  claudeProxyState: {
    enabled: false,
    localBaseUrl: "",
    activeProviderId: "",
    failoverProviderIds: []
  },
  codexProxyState: {
    enabled: false,
    localBaseUrl: "",
    activeProviderId: "",
    failoverProviderIds: [],
    accountModel: ""
  },
  providers: [],
  rules: {
    supportedClis: [],
    prompts: [],
    profiles: {},
    runtimeState: {}
  },
  runtimeConfigSchemas: {},
  runtimeModels: [],
  runtimeProviderState: {},
  runtimeProfiles: [],
  diagnostics: [],
  paths: {
    workspaceRoot: "",
    skillsDir: "",
    promptsDir: "",
    promptProfilesDir: "",
    reposDir: "",
    sessionRecycleDir: "",
    storageDir: ""
  },
  appSettings: {
    dataPath: "",
    defaultDataPath: "",
    settingsFilePath: "",
    restartRequired: false,
    cliConfigPaths: {
      claude: "",
      codex: ""
      // 当前版本暂不启用 Gemini。
      // gemini: ""
    },
    defaultCliConfigPaths: {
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
      fileName: ""
    },
    koofrSync: {
      provider: "koofr",
      webdavUrl: "",
      username: "",
      password: "",
      fileName: ""
    },
    localBackup: {
      enabled: true,
      intervalMinutes: 60,
      maxCount: 20,
      lastBackupAt: 0
    },
    desktop: { enabled: false, petId: "" },
    system: {
      closeAction: "ask",
      quickSwitchVisible: true,
      quickSwitchTools: {},
      autoLaunchEnabled: false
    }
  },
  refreshedAt: 0
})

const activeView = ref(
  baseNavItems.some((item) => item.id === queryView) ? queryView : "calendar"
)
// 深链接返回默认主页面，从主界面进入时记住实际来源。
const lastMainView = ref(
  activeView.value === "assistant" ? "calendar" : activeView.value
)
watch(
  activeView,
  (view, previous) => {
    if (view === "assistant" && previous !== "assistant")
      lastMainView.value = previous
  },
  { flush: "sync" }
)
const showLogsTab = ref(false)
// 主窗口重建时从 URL 恢复入口，已有窗口通过事件接收工具请求。
const queryTool = new URLSearchParams(window.location.search).get("tool")
const toolRequest = ref(queryTool ? { toolId: queryTool } : null)
const assistantSettingsRequest = ref(queryTool === "assistant-settings" ? 1 : 0)
if (assistantSettingsRequest.value) {
  activeView.value = "settings"
  toolRequest.value = null
}
if (queryTool === "assistant") {
  activeView.value = "assistant"
  toolRequest.value = null
}
const sidebarTitleClickCount = ref(0)
const appLogs = ref([])
const appLogPath = ref("")
const appLogDates = ref([])
const appLogDate = ref("")
const appLogHasMore = ref(false)
let appLogLoadRequest = 0
const sidebarCollapsed = ref(false)
const toolWorkspaceActive = ref(false)
const selectedSkillName = ref("")
const skillTrashItems = ref([])
const showCreateSkill = ref(false)
const showImportSkills = ref(false)
const showAddRepo = ref(false)
const showCloseConfirm = ref(false)
const closeRemember = ref(false)
const releaseAnnouncement = ref(null)
const announcementSaving = ref(false)
const updateDialog = reactive({
  open: false,
  phase: "idle",
  message: "",
  version: "",
  releaseNotes: "",
  percent: 0,
  transferred: 0,
  total: 0,
  bytesPerSecond: 0,
  installDirectory: "",
  manual: false
})
const importCandidates = ref([])
const localBackups = ref([])
const localBackupDirectory = ref("")
const restorePreview = ref(null)
const restoreSource = ref(null)
const cloudRestoreProgress = ref(null)
const cloudBackupView = ref(null)
const selectedCloudBackupPath = ref("")
const { loading: pending, withGlobalLoading } = useGlobalLoading()

let unsubscribe = null
let unsubscribeClose = null
let unsubscribeUpdate = null
let dismissedUpdateVersion = ""
let unsubscribeTool = null
let unsubscribeScreenshotError = null

function toggleTheme() {
  themeMode.value = themeMode.value === "dark" ? "light" : "dark"
  applyTheme(themeMode.value)

  try {
    window.localStorage.setItem(themeStorageKey, themeMode.value)
  } catch {
    // 本地存储不可用时，仍保留当前窗口的主题切换能力。
  }
}

function handleStoredThemeChange(event) {
  if (
    event.key !== themeStorageKey ||
    (event.newValue !== "light" && event.newValue !== "dark")
  ) {
    return
  }

  themeMode.value = event.newValue
  applyTheme(themeMode.value)
}

const navItems = computed(() =>
  showLogsTab.value
    ? [...baseNavItems, { id: "logs", label: "日志", icon: Info }]
    : baseNavItems
)

const selectedSkill = computed(() => {
  return (
    state.skills.find((item) => item.name === selectedSkillName.value) || null
  )
})

const currentPlaceholder = computed(() => {
  return placeholderMap[activeView.value] || placeholderMap.sessions
})

// 区分本机正在使用的数据和各种备份来源。
const restoreBackupLabel = computed(() => {
  if (restoreSource.value?.type !== "cloud") return "本地备份"
  return restoreSource.value.cloudSync?.provider === "koofr"
    ? "Koofr 云备份"
    : "坚果云备份"
})

const restorePreviewDescription = computed(() => {
  const source = restoreSource.value
  const fileName = source?.fileName || source?.filePath?.split(/[\\/]/).pop()
  return fileName
    ? `${restoreBackupLabel.value} · ${fileName}`
    : restoreBackupLabel.value
})

const cloudBackupDescription = computed(() => {
  if (!cloudBackupView.value) {
    return ""
  }

  return `${cloudBackupView.value.providerName} · ${cloudBackupView.value.fileName} · 创建于 ${formatCloudBackupTime(
    cloudBackupView.value.backup.createdAt
  )}`
})

const selectedCloudBackupEntry = computed(() => {
  return (
    cloudBackupView.value?.backup.entries.find(
      (entry) => entry.path === selectedCloudBackupPath.value
    ) || null
  )
})

async function bootstrap() {
  // 预热浮窗复用内存状态，仅主页面执行完整初始化和备份加载。
  if (isQuickSwitchPanel || isToolWindow) {
    try {
      unsubscribe = await appApi.onStateChangedReady(updateState)
      updateState(
        await (isToolWindow
          ? appApi.bootstrapToolWindow()
          : appApi.bootstrapQuickSwitch())
      )
      quickSwitchReady.value = true
    } catch (error) {
      showErrorMessage(error)
    }
    return
  }
  await withGlobalLoading(async () => {
    try {
      updateState(await appApi.bootstrap())
      quickSwitchReady.value = true
      unsubscribe = appApi.onStateChanged((nextState) => {
        const previousLocalBackupAt =
          state.appSettings.localBackup?.lastBackupAt || 0
        updateState(nextState)
        const nextLocalBackupAt =
          state.appSettings.localBackup?.lastBackupAt || 0

        if (nextLocalBackupAt !== previousLocalBackupAt) {
          refreshLocalBackups(false)
        }
      })
    } catch (error) {
      showErrorMessage(error)
    }
  })
  refreshLocalBackups(false)
  if (quickSwitchReady.value) loadReleaseAnnouncement()
}

async function loadReleaseAnnouncement() {
  try {
    releaseAnnouncement.value = await appApi.getReleaseAnnouncement()
  } catch (error) {
    showErrorMessage(error)
  }
}

async function dismissReleaseAnnouncement(options) {
  if (options?.remember === false) {
    releaseAnnouncement.value = null
    return
  }
  if (announcementSaving.value || !releaseAnnouncement.value) return
  announcementSaving.value = true
  try {
    await appApi.dismissReleaseAnnouncement()
    releaseAnnouncement.value = null
  } catch (error) {
    showErrorMessage(error)
  } finally {
    announcementSaving.value = false
  }
}

// 只在独立工具页面挂载完成后显示窗口，主面板已打开时由后端保持隐藏。
async function markToolWindowReady() {
  try {
    await appApi.markToolWindowReady({ toolId: queryTool })
  } catch (error) {
    showErrorMessage(error)
  }
}

async function openMainFromTool(toolId) {
  try {
    await appApi.showMainPanel({ toolId })
  } catch (error) {
    showErrorMessage(error)
  }
}

function updateState(nextState) {
  // 配置中心状态也由后端事件同步，主窗口和独立工具窗口保持一致。
  if ("serviceProviders" in nextState) {
    state.serviceProviders = nextState.serviceProviders || {}
  }
  if ("assistantCatalog" in nextState) {
    state.assistantCatalog = nextState.assistantCatalog
  }
  if ("cliTargets" in nextState) {
    state.cliTargets = nextState.cliTargets || []
  }
  if ("skills" in nextState) {
    state.skills = nextState.skills || []
  }
  if ("skillGroups" in nextState) {
    state.skillGroups = nextState.skillGroups || []
  }
  if ("skillRepositories" in nextState) {
    state.skillRepositories = nextState.skillRepositories || []
  }
  if ("repos" in nextState) {
    state.repos = nextState.repos || []
  }
  if ("sessions" in nextState) {
    state.sessions = nextState.sessions || []
  }
  if ("usage" in nextState) {
    state.usage = nextState.usage || {}
  }
  if ("codexAccounts" in nextState) {
    state.codexAccounts = nextState.codexAccounts || []
  }
  if ("codexLoginState" in nextState) {
    state.codexLoginState = nextState.codexLoginState || null
  }
  if ("claudeProxyState" in nextState) {
    state.claudeProxyState = nextState.claudeProxyState || {
      enabled: false,
      localBaseUrl: "",
      activeProviderId: "",
      failoverProviderIds: []
    }
  }
  if ("codexProxyState" in nextState) {
    state.codexProxyState = nextState.codexProxyState || {
      enabled: false,
      localBaseUrl: "",
      activeProviderId: "",
      failoverProviderIds: [],
      accountModel: ""
    }
  }
  if ("providers" in nextState) {
    state.providers = nextState.providers || []
  }
  if ("rules" in nextState) {
    state.rules = nextState.rules || state.rules
  }
  if ("runtimeConfigSchemas" in nextState) {
    state.runtimeConfigSchemas = nextState.runtimeConfigSchemas || {}
  }
  if ("runtimeModels" in nextState) {
    state.runtimeModels = nextState.runtimeModels || []
  }
  if ("runtimeProviderState" in nextState) {
    state.runtimeProviderState = nextState.runtimeProviderState || {}
  }
  if ("runtimeProfiles" in nextState) {
    state.runtimeProfiles = nextState.runtimeProfiles || []
  }
  if ("diagnostics" in nextState) {
    state.diagnostics = nextState.diagnostics || []
  }
  if ("paths" in nextState) {
    state.paths = nextState.paths || state.paths
  }
  if ("appSettings" in nextState) {
    state.appSettings = nextState.appSettings || state.appSettings
  }
  if ("refreshedAt" in nextState) {
    state.refreshedAt = nextState.refreshedAt || 0
  }

  if (!("claudeProxyState" in nextState) && !state.claudeProxyState) {
    state.claudeProxyState = {
      enabled: false,
      localBaseUrl: "",
      activeProviderId: "",
      failoverProviderIds: []
    }
  }
  if (!("codexProxyState" in nextState) && !state.codexProxyState) {
    state.codexProxyState = {
      enabled: false,
      localBaseUrl: "",
      activeProviderId: "",
      failoverProviderIds: [],
      accountModel: ""
    }
  }
  if (
    selectedSkillName.value &&
    !state.skills.find((item) => item.name === selectedSkillName.value)
  ) {
    selectedSkillName.value = ""
  }
}

async function handleSidebarTitleClick() {
  sidebarTitleClickCount.value += 1

  if (sidebarTitleClickCount.value < 10) {
    return
  }

  // 每累计点击十次切换日志入口，隐藏时仅退出当前日志页。
  sidebarTitleClickCount.value = 0
  showLogsTab.value = !showLogsTab.value
  if (showLogsTab.value) {
    activeView.value = "logs"
    await loadAppLogs()
  } else if (activeView.value === "logs") {
    activeView.value = "providers"
  }
}

async function loadAppLogs(date = appLogDate.value) {
  const request = ++appLogLoadRequest
  const result = await appApi.getAppLogs({ date })
  if (request !== appLogLoadRequest) return

  appLogs.value = result.logs || []
  appLogPath.value = result.filePath || ""
  appLogDates.value = result.dates || []
  appLogDate.value = date
  appLogHasMore.value = Boolean(result.hasMore)
}

async function clearAppLogs() {
  appLogLoadRequest += 1
  const result = await appApi.clearAppLogs()

  appLogs.value = result.logs || []
  appLogPath.value = result.filePath || ""
  appLogDates.value = result.dates || []
  appLogDate.value = ""
  appLogHasMore.value = false
}

function formatCloudBackupTime(value) {
  const timestamp = Number(value || 0)

  if (!timestamp) {
    return "未知时间"
  }

  return new Intl.DateTimeFormat("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit"
  }).format(new Date(timestamp))
}

function formatBackupEntrySize(value) {
  const size = Number(value || 0)

  if (size < 1024) {
    return `${size} B`
  }

  if (size < 1024 * 1024) {
    return `${(size / 1024).toFixed(1)} KB`
  }

  return `${(size / 1024 / 1024).toFixed(2)} MB`
}

async function runAction(action) {
  return withGlobalLoading(async () => {
    try {
      const nextState = await action()
      if (nextState && typeof nextState === "object") {
        updateState(nextState)
      }
      return true
    } catch (error) {
      showErrorMessage(error)
      return false
    }
  })
}

function selectSkill(skill) {
  selectedSkillName.value = skill.name
}

function showErrorMessage(error) {
  createMessage.error(error.message || String(error))
}

function getProxyState(cli) {
  if (cli === "claude") {
    return state.claudeProxyState
  }

  if (cli === "codex") {
    return state.codexProxyState
  }

  return null
}

function getProxyApi(cli) {
  if (cli === "claude") {
    return {
      enable: proxyApi.enableClaudeProxy,
      disable: proxyApi.disableClaudeProxy,
      addProvider: proxyApi.addClaudeProxyProvider,
      removeProvider: proxyApi.removeClaudeProxyProvider,
      activateProvider: proxyApi.activateClaudeProxyProvider
    }
  }

  if (cli === "codex") {
    return {
      enable: proxyApi.enableCodexProxy,
      disable: proxyApi.disableCodexProxy,
      addProvider: proxyApi.addCodexProxyProvider,
      removeProvider: proxyApi.removeCodexProxyProvider,
      activateProvider: proxyApi.activateCodexProxyProvider
    }
  }

  return null
}

function showSuccessMessage(message) {
  createMessage.success(message)
}

function showWarningMessage(message) {
  createMessage.warning(message)
}

function applyUpdateStatus(status = {}) {
  updateDialog.phase = status.phase || "idle"
  updateDialog.message = status.message || ""
  updateDialog.version = status.version || ""
  updateDialog.releaseNotes = status.releaseNotes || ""
  updateDialog.percent = Number(status.percent || 0)
  updateDialog.transferred = Number(status.transferred || 0)
  updateDialog.total = Number(status.total || 0)
  updateDialog.bytesPerSecond = Number(status.bytesPerSecond || 0)
  updateDialog.installDirectory =
    status.installDirectory || updateDialog.installDirectory || ""
  updateDialog.manual = Boolean(status.manual)

  if (
    updateDialog.phase === "error" &&
    updateDialog.manual &&
    updateDialog.message
  ) {
    console.error("[update]", updateDialog.message)
    createMessage.error(updateDialog.message)
  }

  if (updateDialog.phase === "idle" || isQuickSwitchPanel) {
    updateDialog.open = false
    return
  }

  updateDialog.open =
    updateDialog.manual ||
    updateDialog.phase === "downloading" ||
    (updateDialog.phase === "available" &&
      updateDialog.version !== dismissedUpdateVersion)
}

async function refreshState() {
  await runAction(() => appApi.refresh())
}

// 设置中的模式切换完成后刷新所有配置投影，页面只按已保存的模式渲染。
async function switchProviderBackend(backend) {
  const success = await runAction(async () => {
    try {
      await serviceProviderApi.invoke("switch-backend", { backend })
    } finally {
      updateState(await appApi.refresh())
    }
  })
  if (success) {
    showSuccessMessage(
      backend === "service"
        ? "已启用新模式，Codex 配置同步结果可在配置页查看"
        : "已恢复旧模式"
    )
    if (backend === "service") activeView.value = "providers"
  }
  return success
}

async function refreshSessions() {
  // Session 索引只从当前设备的 CLI 目录重新生成。
  await runAction(() => appApi.ensureSessionsReady())
}

// 连续修改按顺序落盘，队列保留在主界面，离开设置页也不会丢弃已提交的修改。
let settingsSaveQueue = Promise.resolve()
function saveSettings(payload) {
  const patch = JSON.parse(JSON.stringify(payload))
  settingsSaveQueue = settingsSaveQueue.then(async () => {
    try {
      updateState(await settingsApi.saveSettings(patch))
      showSuccessMessage("修改已保存")
      if (patch.localBackup) await refreshLocalBackups(false)
      return true
    } catch (error) {
      showErrorMessage(error)
      return false
    }
  })
  return settingsSaveQueue
}

async function checkForAppUpdates() {
  applyUpdateStatus({
    phase: "checking",
    message: "正在检查更新...",
    manual: true
  })

  try {
    applyUpdateStatus(await appApi.checkForUpdates())
  } catch (error) {
    applyUpdateStatus({
      phase: "error",
      message: error.message || String(error),
      manual: true
    })
  }
}

async function downloadAppUpdate() {
  applyUpdateStatus({
    ...updateDialog,
    phase: "downloading",
    message: `正在下载新版本 ${updateDialog.version || ""}`.trim(),
    manual: true,
    percent: 0,
    transferred: 0,
    total: 0,
    bytesPerSecond: 0
  })

  try {
    applyUpdateStatus(await appApi.downloadUpdate())
  } catch (error) {
    console.error("[update:download]", error)
    applyUpdateStatus({
      phase: "error",
      message: error.message || String(error),
      manual: true
    })
  }
}

async function installAppUpdate() {
  try {
    applyUpdateStatus(
      await appApi.installUpdate({
        installDirectory: updateDialog.installDirectory
      })
    )
  } catch (error) {
    applyUpdateStatus({
      phase: "error",
      message: error.message || String(error),
      manual: true
    })
  }
}

async function closeUpdateDialog() {
  if (["checking", "downloading", "installing"].includes(updateDialog.phase)) {
    return
  }

  updateDialog.open = false
  // “稍后”只暂缓本次运行中的同一版本，手动检查和后续新版本仍正常提示。
  if (updateDialog.phase === "available") {
    dismissedUpdateVersion = updateDialog.version
  }

  try {
    await appApi.dismissUpdate()
  } catch (error) {
    showErrorMessage(error)
  }
}

async function exportDataBackup() {
  await withGlobalLoading(async () => {
    try {
      const result = await dataApi.exportDataBackup()

      if (result?.canceled) {
        return
      }

      showSuccessMessage("配置数据已加密导出。")
    } catch (error) {
      showErrorMessage(error)
    }
  })
}

async function restoreDataBackup() {
  await withGlobalLoading(async () => {
    try {
      const result = await dataApi.previewDataBackupRestore()

      if (result?.canceled) {
        return
      }

      openRestorePreview(result, "file")
    } catch (error) {
      showErrorMessage(error)
    }
  })
}

async function refreshLocalBackups(showMessage = true) {
  try {
    const result = await dataApi.listLocalBackups()
    localBackups.value = result.backups || []
    localBackupDirectory.value = result.directory || ""

    if (showMessage) {
      showSuccessMessage("本地备份列表已刷新。")
    }
  } catch (error) {
    showErrorMessage(error)
  }
}

async function createLocalBackup() {
  await withGlobalLoading(async () => {
    try {
      const result = await dataApi.createLocalBackup()
      localBackups.value = result.backups || []
      localBackupDirectory.value =
        result.directory || localBackupDirectory.value

      if (result.state) {
        updateState(result.state)
      }

      showSuccessMessage("本地备份已创建。")
    } catch (error) {
      showErrorMessage(error)
    }
  })
}

async function previewLocalBackupRestore(backup) {
  await withGlobalLoading(async () => {
    try {
      const result = await dataApi.previewLocalBackupRestore({
        backupId: backup.id
      })
      openRestorePreview(result, "local")
    } catch (error) {
      showErrorMessage(error)
    }
  })
}

async function pushCloudBackup(payload) {
  await withGlobalLoading(async () => {
    try {
      const result = await dataApi.pushCloudBackup(payload)

      if (result?.state) {
        updateState(result.state)
      }

      const providerName = payload.provider === "koofr" ? "Koofr" : "坚果云"
      // 已确认两端一致时，提示用户本次省去了上传。
      showSuccessMessage(
        result?.skippedUpload
          ? `${providerName}备份已是最新。`
          : `配置数据已推送到${providerName}。`
      )
    } catch (error) {
      showErrorMessage(error)
    }
  })
}

async function inspectCloudBackup(payload) {
  await withGlobalLoading(async () => {
    try {
      const result = await dataApi.inspectCloudBackup(payload)

      // 查看器保留云端来源，避免同名备份无法区分服务。
      cloudBackupView.value = {
        ...result,
        providerName: payload.provider === "koofr" ? "Koofr" : "坚果云"
      }
      selectedCloudBackupPath.value =
        result.backup?.entries.find(
          (entry) => entry.path === "app-settings.json"
        )?.path ||
        result.backup?.entries.find((entry) => entry.type === "file")?.path ||
        ""
    } catch (error) {
      showErrorMessage(error)
    }
  })
}

async function pullCloudBackup(payload) {
  if (cloudRestoreProgress.value) return
  const previewId = crypto.randomUUID()
  cloudRestoreProgress.value = {
    previewId,
    stage: "starting",
    canceling: false
  }
  let unsubscribeProgress
  try {
    // 每次请求只接受自己的进度事件，取消或结束后释放监听。
    unsubscribeProgress = await dataApi.onCloudPreviewProgress((progress) => {
      if (cloudRestoreProgress.value?.previewId === progress.previewId) {
        Object.assign(cloudRestoreProgress.value, progress)
      }
    })
    const result = await dataApi.previewCloudBackupRestore({
      ...payload,
      previewId
    })
    if (!result.canceled) {
      openRestorePreview({ ...result, cloudSync: payload }, "cloud")
    }
  } catch (error) {
    showErrorMessage(error)
  } finally {
    unsubscribeProgress?.()
    cloudRestoreProgress.value = null
  }
}

async function cancelCloudRestorePreview() {
  const progress = cloudRestoreProgress.value
  // 首个阶段事件表示后端已经登记了可取消的请求。
  if (!progress || progress.stage === "starting" || progress.canceling) return
  progress.canceling = true
  try {
    await dataApi.cancelCloudBackupPreview(progress.previewId)
  } catch (error) {
    progress.canceling = false
    showErrorMessage(error)
  }
}

function closeCloudBackupView() {
  cloudBackupView.value = null
  selectedCloudBackupPath.value = ""
}

function openRestorePreview(result, type) {
  restorePreview.value = result.preview
  restoreSource.value = {
    type,
    restoreId: result.restoreId,
    filePath: result.filePath || "",
    fileName: result.fileName || "",
    backupId: result.backupId || "",
    cloudSync: result.cloudSync || null
  }
}

function closeRestorePreview(force = false) {
  if (pending.value && !force) {
    return
  }

  restorePreview.value = null
  restoreSource.value = null
}

async function confirmRestore(payload) {
  const source = restoreSource.value

  if (!source) {
    return
  }

  await withGlobalLoading(async () => {
    try {
      const choices = payload?.choices || {}
      const restorePayload = {
        restoreId: source.restoreId,
        choices
      }
      const result =
        source.type === "cloud"
          ? await dataApi.pullCloudBackup({
              restoreId: source.restoreId,
              choices,
              cloudSync: { ...source.cloudSync }
            })
          : source.type === "local"
            ? await dataApi.restoreLocalBackup(restorePayload)
            : await dataApi.restoreDataBackup(restorePayload)

      updateState(result.state)
      if (result.backups) {
        localBackups.value = result.backups
      }
      if (result.directory) {
        localBackupDirectory.value = result.directory
      }
      closeRestorePreview(true)
      showSuccessMessage(
        source.type === "cloud"
          ? `已从${
              source.cloudSync?.provider === "koofr" ? "Koofr" : "坚果云"
            }兼容恢复配置数据。`
          : source.type === "local"
            ? "已从本地备份兼容恢复配置数据。"
            : "配置数据已兼容恢复。"
      )
    } catch (error) {
      showErrorMessage(error)
    }
  })
}

async function createSkill(payload) {
  const success = await runAction(() => skillApi.createSkill(payload))

  if (success) {
    showCreateSkill.value = false
    activeView.value = "skills"
  }
}

async function importSkillsFromCli() {
  await withGlobalLoading(async () => {
    try {
      const preview = await skillApi.previewSkillsFromCli()
      const candidates = Array.isArray(preview) ? preview : preview.candidates
      const conflicts = Array.isArray(preview) ? [] : preview.conflicts

      importCandidates.value = {
        candidates,
        conflicts
      }

      if (!candidates.length && !conflicts.length) {
        showSuccessMessage("当前没有可导入的 Skill。")
        return
      }

      showImportSkills.value = true
    } catch (error) {
      showErrorMessage(error)
    }
  })
}

async function importSkillFromZip() {
  try {
    const zipPath = await systemApi.selectFile({
      title: "选择 Skill zip 压缩包",
      filters: [{ name: "Zip 压缩包", extensions: ["zip"] }]
    })

    if (!zipPath) {
      return
    }

    let importResult = null
    const success = await runAction(async () => {
      const result = await skillApi.importSkillFromZip({ zipPath })

      importResult = result.zipImport || null
      return result.state || result
    })

    if (success) {
      activeView.value = "skills"
      showSuccessMessage(formatZipImportMessage(importResult))
    }
  } catch (error) {
    showErrorMessage(error)
  }
}

function formatZipImportMessage(result) {
  const imported = result?.imported || []
  const skipped = result?.skipped || []

  if (imported.length) {
    const names = imported.map((item) => item.name).join("、")

    return `Skill zip 已导入 ${imported.length} 个：${names}`
  }

  if (skipped.length) {
    return "zip 中的 Skill 已存在，无需重复导入。"
  }

  return "Skill zip 已导入。"
}

async function confirmImportSkills(payload) {
  const success = await runAction(() => skillApi.importSkillsFromCli(payload))

  if (success) {
    showImportSkills.value = false
    importCandidates.value = []
    activeView.value = "skills"
    showSuccessMessage("选中的 Skill 已导入并挂载到对应 CLI。")
  }
}

async function installSkill(payload) {
  await runAction(() => skillApi.installSkill(payload))
}

async function batchSkillAction(payload) {
  let batchResult = null
  const success = await runAction(async () => {
    const result = await skillApi.batchSkillAction(payload)

    batchResult = result.batch || null
    return result.state || result
  })

  if (success) {
    showSuccessMessage(formatBatchSkillMessage(payload.action, batchResult))
  }
}

async function saveSkillGroup(payload) {
  const success = await runAction(async () => {
    const result = await skillApi.saveSkillGroup(payload)

    return result.state || result
  })

  if (success) {
    showSuccessMessage("Skill 分组已保存。")
  }
}

async function removeSkillGroup(payload) {
  const success = await runAction(async () => {
    const result = await skillApi.removeSkillGroup(payload)

    return result.state || result
  })

  if (success) {
    showSuccessMessage("Skill 分组已删除。")
  }
}

async function removeSkillGroupItems(payload) {
  const success = await runAction(async () => {
    const result = await skillApi.removeSkillGroupItems(payload)

    return result.state || result
  })

  if (success) {
    showSuccessMessage("已移出 Skill 分组。")
  }
}

async function setSkillEnabled(payload) {
  const success = await runAction(() => skillApi.setSkillEnabled(payload))

  if (success) {
    showSuccessMessage(payload.enabled ? "Skill 已恢复。" : "Skill 已禁用。")
  }
}

async function deleteSkills(payload) {
  let deleteResult = null
  const success = await runAction(async () => {
    const result = await skillApi.deleteSkills(payload)

    deleteResult = result.delete || null
    return result.state || result
  })

  if (success) {
    skillTrashItems.value = deleteResult?.trash || []
    showSuccessMessage(formatDeleteSkillMessage(deleteResult))
  }
}

async function loadSkillTrash() {
  try {
    const result = await skillApi.getSkillTrash()

    skillTrashItems.value = result.items || []
  } catch (error) {
    showErrorMessage(error)
  }
}

async function restoreSkillTrash(payload) {
  let trashResult = null
  const success = await runAction(async () => {
    const result = await skillApi.restoreSkillTrash(payload)

    trashResult = result.trash || null
    return result.state || result
  })

  if (success) {
    skillTrashItems.value = trashResult?.trash || []
    showSuccessMessage(
      formatTrashActionMessage("恢复", trashResult?.restored || [])
    )
  }
}

async function purgeSkillTrash(payload) {
  try {
    const result = await skillApi.purgeSkillTrash(payload)
    const trashResult = result.trash || null

    skillTrashItems.value = trashResult?.trash || []
    showSuccessMessage(
      formatTrashActionMessage("永久删除", trashResult?.purged || [])
    )
  } catch (error) {
    showErrorMessage(error)
  }
}

function formatBatchSkillMessage(action, result) {
  const count = result?.successes?.length || 0
  const errorCount = result?.errors?.length || 0
  const actionLabel =
    {
      "install-all": "安装",
      "uninstall-all": "卸载",
      enable: "恢复",
      disable: "禁用"
    }[action] || "处理"
  const suffix = errorCount ? `，${errorCount} 个失败` : ""

  return `已${actionLabel} ${count} 个 Skill${suffix}。`
}

function formatDeleteSkillMessage(result) {
  const count = result?.deleted?.length || 0
  const errorCount = result?.errors?.length || 0
  const suffix = errorCount ? `，${errorCount} 个失败` : ""

  return `已删除 ${count} 个 Skill 到回收站${suffix}。`
}

function formatTrashActionMessage(action, items) {
  return `已${action} ${items.length} 个 Skill。`
}

async function addSkillRepository(payload) {
  const success = await runAction(() => skillApi.addSkillRepository(payload))

  if (success) {
    activeView.value = "skills"
    showSuccessMessage("Skill 仓库已添加。")
  }
}

async function refreshSkillRepository(payload) {
  const success = await runAction(() =>
    skillApi.refreshSkillRepository(payload)
  )

  if (success) {
    showSuccessMessage("Skill 仓库已刷新。")
  }
}

async function removeSkillRepository(payload) {
  const success = await runAction(() => skillApi.removeSkillRepository(payload))

  if (success) {
    showSuccessMessage("Skill 仓库已删除。")
  }
}

async function installSkillFromRepository(payload) {
  const success = await runAction(() =>
    skillApi.installSkillFromRepository(payload)
  )

  if (success) {
    showSuccessMessage("仓库 Skill 已安装到本地。")
  }
}

async function uninstallSkill(payload) {
  await runAction(() => skillApi.uninstallSkill(payload))
}

async function repairSkill(payload) {
  await runAction(() => skillApi.repairSkill(payload))
}

async function addRepo(payload) {
  const success = await runAction(() => repoApi.addRepo(payload))

  if (success) {
    showAddRepo.value = false
    activeView.value = "tools"
  }
}

async function deleteSession(sessionId) {
  await runAction(() => sessionApi.deleteSession({ sessionId }))
}

async function saveProvider(payload, onSuccess) {
  const restoringProvider =
    state.providers.find((item) => item.id === payload.id)?.enabled === false &&
    payload.enabled === true
  const success = await runAction(() => providerApi.saveProvider(payload))

  if (success) {
    onSuccess?.()
    showSuccessMessage(
      payload.enabled === false
        ? "Provider 已禁用。"
        : restoringProvider
          ? "Provider 已恢复。"
          : "Provider 已保存。"
    )
  }
}

async function saveRule(payload) {
  const success = await runAction(() => ruleApi.saveRule(payload))

  if (success) {
    showSuccessMessage("Prompt 已保存。")
  }
}

async function deleteRule(ruleId) {
  const success = await runAction(() => ruleApi.deleteRule({ ruleId }))

  if (success) {
    showSuccessMessage("Prompt 已删除。")
  }
}

async function enableRule(payload) {
  const success = await runAction(() => ruleApi.enableRule(payload))

  if (success) {
    showSuccessMessage("Prompt 已启用并同步到全局文件。")
  }
}

async function toggleRule(payload) {
  const success = await runAction(() => ruleApi.toggleRule(payload))

  if (success && payload.enabled === false) {
    showSuccessMessage("Prompt 已取消启用。")
  }
}

async function importRule(payload) {
  const success = await runAction(() => ruleApi.importGlobalRule(payload))

  if (success) {
    showSuccessMessage("已导入当前全局 Prompt。")
  }
}

async function resolveRuleImportConflict(payload) {
  const success = await runAction(() =>
    ruleApi.resolveRuleImportConflict(payload)
  )

  if (success) {
    if (payload.source === "manager") {
      showSuccessMessage("已保留管理器版本。")
    } else {
      showSuccessMessage("已使用全局版本更新相似 Prompt。")
    }
  }
}

async function resolveRuleDrift(payload) {
  const success = await runAction(() => ruleApi.resolveRuleDrift(payload))

  if (success) {
    showSuccessMessage("Prompt Drift 已处理。")
  }
}

async function deleteProvider(providerId) {
  const success = await runAction(() =>
    providerApi.deleteProvider({ providerId })
  )

  if (success) {
    showSuccessMessage("Provider 已删除。")
  }
}

async function startCodexOfficialLogin(payload) {
  const success = await runAction(() =>
    accountApi.startCodexOfficialLogin(payload)
  )

  if (success) {
    showWarningMessage("已打开浏览器，请完成 Codex 官方登录。")
  }
}

async function cancelCodexOfficialLogin() {
  await runAction(() => accountApi.cancelCodexOfficialLogin())
}

async function importCodexAuthJson(payload) {
  const success = await runAction(() => accountApi.importCodexAuthJson(payload))

  if (success) {
    showSuccessMessage("Codex 登录 JSON 已导入。")
  }
}

async function enableCodexAccount(payload) {
  const shouldDisableCodexProxy = state.codexProxyState.enabled
  const success = await runAction(async () => {
    if (shouldDisableCodexProxy) {
      await proxyApi.disableCodexProxy()
    }

    return accountApi.enableCodexAccount(payload)
  })

  if (success) {
    showSuccessMessage(
      shouldDisableCodexProxy
        ? "Codex 代理接管已关闭，官方账号已启用。"
        : "Codex 官方账号已启用。"
    )
  }
}

async function clearCodexAccount() {
  const success = await runAction(() => accountApi.clearCodexAccount())

  if (success) {
    showSuccessMessage("Codex 官方账号已取消启用。")
  }
}

async function deleteCodexAccount(payload) {
  const success = await runAction(() => accountApi.deleteCodexAccount(payload))

  if (success) {
    showSuccessMessage("Codex 官方账号已删除。")
  }
}

async function disableCodexAccount(payload) {
  const success = await runAction(() => accountApi.disableCodexAccount(payload))

  if (success) {
    showSuccessMessage("Codex 官方账号已禁用。")
  }
}

async function restoreCodexAccount(payload) {
  const success = await runAction(() => accountApi.restoreCodexAccount(payload))

  if (success) {
    showSuccessMessage("Codex 官方账号已恢复。")
  }
}

async function refreshCodexAccount(payload) {
  const { onSettled, showSuccess, ...input } = payload

  try {
    updateState(await accountApi.refreshCodexAccount(input))

    if (showSuccess !== false) {
      showSuccessMessage("Codex 官方账号额度已刷新。")
    }
  } catch (error) {
    // 刷新失败由后端同步账号状态，同时向用户显示实际失败原因。
    showErrorMessage(error)
  } finally {
    if (onSettled) {
      onSettled()
    }
  }
}

async function refreshCodexAccounts() {
  if (state.serviceProviders?.backend === "service") return
  if (!state.codexAccounts.length) {
    return
  }

  await Promise.all(
    state.codexAccounts.map(async (account) => {
      if (account.disabled) {
        return
      }

      try {
        updateState(
          await accountApi.refreshCodexAccount({
            accountId: account.id,
            syncAuth: false
          })
        )
      } catch (error) {
        showErrorMessage(error)
      }
    })
  )
}

async function updateCodexAccountProxy(payload) {
  const success = await runAction(() =>
    accountApi.updateCodexAccountProxy(payload)
  )

  if (success) {
    showSuccessMessage("Codex 官方账号代理已保存。")
  }
}

async function enableCodexProxy(payload) {
  const success = await runAction(() => proxyApi.enableCodexProxy(payload))

  if (success) {
    showSuccessMessage("Codex 代理接管已开启。")
  }
}

async function enableClaudeProxy(payload) {
  const success = await runAction(() => proxyApi.enableClaudeProxy(payload))

  if (success) {
    showSuccessMessage("Claude 代理接管已开启。")
  }
}

async function disableClaudeProxy() {
  const success = await runAction(() => proxyApi.disableClaudeProxy())

  if (success) {
    showSuccessMessage("Claude 代理接管已关闭。")
  }
}

async function addClaudeProxyProvider(payload) {
  const success = await runAction(() =>
    proxyApi.addClaudeProxyProvider(payload)
  )

  if (success) {
    showSuccessMessage("Provider 已加入代理接管列表。")
  }
}

async function removeClaudeProxyProvider(payload) {
  const success = await runAction(() =>
    proxyApi.removeClaudeProxyProvider(payload)
  )

  if (success) {
    showSuccessMessage("Provider 已移出代理接管列表。")
  }
}

async function activateClaudeProxyProvider(payload) {
  const shouldEnableProxy = !state.claudeProxyState.enabled
  const success = await runAction(async () => {
    const nextState = await proxyApi.activateClaudeProxyProvider(payload)

    if (shouldEnableProxy) {
      return proxyApi.enableClaudeProxy({})
    }

    return nextState
  })

  if (success) {
    showSuccessMessage(
      shouldEnableProxy ? "Claude 代理接管已开启。" : "代理接管目标已切换。"
    )
  }
}

async function disableCodexProxy() {
  const success = await runAction(() => proxyApi.disableCodexProxy())

  if (success) {
    showSuccessMessage("Codex 代理接管已关闭。")
  }
}

async function addCodexProxyProvider(payload) {
  const success = await runAction(() => proxyApi.addCodexProxyProvider(payload))

  if (success) {
    showSuccessMessage("Provider 已加入代理接管列表。")
  }
}

async function removeCodexProxyProvider(payload) {
  const success = await runAction(() =>
    proxyApi.removeCodexProxyProvider(payload)
  )

  if (success) {
    showSuccessMessage("Provider 已移出代理接管列表。")
  }
}

async function activateCodexProxyProvider(payload) {
  const shouldEnableProxy = !state.codexProxyState.enabled
  const success = await runAction(async () => {
    const nextState = await proxyApi.activateCodexProxyProvider(payload)

    if (shouldEnableProxy) {
      return proxyApi.enableCodexProxy({})
    }

    return nextState
  })

  if (success) {
    showSuccessMessage(
      shouldEnableProxy ? "Codex 代理接管已开启。" : "代理接管目标已切换。"
    )
  }
}

async function saveCodexProxyAccountModel(payload) {
  const success = await runAction(() =>
    proxyApi.saveCodexProxyAccountModel(payload)
  )

  if (success) {
    showSuccessMessage("官方账号接管模型已保存。")
  }
}

async function launchCodexProviderInstance(payload) {
  await withGlobalLoading(async () => {
    try {
      const result = await runtimeApi.launchCodexProviderInstance(payload)

      showSuccessMessage(`Codex 实例已启动：${result.providerName}`)
    } catch (error) {
      showErrorMessage(error)
    }
  })
}

async function launchClaudeProviderInstance(payload) {
  await withGlobalLoading(async () => {
    try {
      const result = await runtimeApi.launchClaudeProviderInstance(payload)

      showSuccessMessage(`Claude 实例已启动：${result.providerName}`)
    } catch (error) {
      showErrorMessage(error)
    }
  })
}

async function saveRuntimeModel(payload) {
  const success = await runAction(() => runtimeApi.saveRuntimeModel(payload))

  if (success) {
    showSuccessMessage("模型已保存。")
  }
}

async function switchRuntime(payload) {
  const proxyApi = getProxyApi(payload.cli)
  const proxyState = getProxyState(payload.cli)
  const shouldDisableProxy = Boolean(proxyState?.enabled)
  const success = await runAction(async () => {
    if (shouldDisableProxy) {
      await proxyApi.disable()
    }

    return runtimeApi.switchRuntime(payload)
  })

  if (success) {
    showSuccessMessage(
      shouldDisableProxy
        ? `${payload.cli === "claude" ? "Claude" : "Codex"} 代理接管已关闭，Runtime Profile 已切换。`
        : "Runtime Profile 已切换。"
    )
  }
}

async function clearRuntime(payload) {
  const success = await runAction(() => runtimeApi.clearRuntime(payload))

  if (success) {
    showSuccessMessage("Runtime Profile 已取消使用。")
  }
}

async function resolveRuntimeDrift(payload) {
  const success = await runAction(() => runtimeApi.resolveRuntimeDrift(payload))

  if (success) {
    showSuccessMessage("Runtime 配置差异已处理。")
  }
}

async function openPath(targetPath) {
  if (!targetPath) {
    return
  }

  await withGlobalLoading(async () => {
    try {
      await systemApi.openPath({ targetPath })
    } catch (error) {
      showErrorMessage(error)
    }
  })
}

async function submitCloseAction(action) {
  showCloseConfirm.value = false

  try {
    await appApi.handleCloseAction({
      action,
      remember: closeRemember.value
    })
  } catch (error) {
    showErrorMessage(error)
  }
}

async function quitApp() {
  try {
    await appApi.handleCloseAction({
      action: "quit",
      remember: false
    })
  } catch (error) {
    showErrorMessage(error)
  }
}

async function uninstallWithoutTrace() {
  try {
    await appApi.uninstallWithoutTrace()
  } catch (error) {
    showErrorMessage(error)
  }
}

const pendingPairingRequest = ref(null)
const pairingLoading = ref(false)
let unsubscribeLanShare = null
let unsubscribeLanShareNative = null

async function handleGlobalPairingResponse(accept) {
  if (!pendingPairingRequest.value || pairingLoading.value) return
  // 后台事件可能在提交期间移除请求，保留本次确认对象，避免误清除后续请求。
  const request = pendingPairingRequest.value
  pairingLoading.value = true
  try {
    await lanShareApi.respondPairing({
      requestId: request.id,
      accept
    })
    if (accept) {
      createMessage.success(`已允许与设备「${request.name}」建立连接`)
    } else {
      createMessage.info(`已拒绝与设备「${request.name}」的连接请求`)
    }
    if (pendingPairingRequest.value?.id === request.id) {
      pendingPairingRequest.value = null
    }
  } catch (err) {
    createMessage.error(err?.message || "处理连接请求失败")
  } finally {
    pairingLoading.value = false
  }
}

onMounted(() => {
  window.addEventListener("storage", handleStoredThemeChange)

  if (isQuickSwitchPanel) {
    document.documentElement.classList.add("quick-switch-html")
    document.body.classList.add("quick-switch-body")
  }

  bootstrap()
  if (isQuickSwitchPanel || isToolWindow) return

  // 托盘和全局快捷键触发的截图错误统一在主面板提示。
  unsubscribeScreenshotError = appApi.onScreenshotError((message) =>
    createMessage.error(String(message))
  )

  unsubscribeTool = appApi.onToolRequested((request) => {
    if (request.toolId === "assistant") {
      toolRequest.value = null
      toolWorkspaceActive.value = false
      activeView.value = "assistant"
      return
    }
    if (request.toolId === "assistant-settings") {
      assistantSettingsRequest.value++
      activeView.value = "settings"
      toolWorkspaceActive.value = false
      return
    }
    toolRequest.value = request
    activeView.value = "tools"
  })

  // 后端启动时已开启后台快传服务，这里只监听全局设备连接配对请求。
  unsubscribeLanShare = lanShareApi.onStateChanged((payload) => {
    const data = payload?.service ? payload : payload?.data || {}
    pendingPairingRequest.value = data?.native?.pairingRequests?.[0] || null
  })
  // 过期和隐藏状态通过轻量事件同步，关闭已经失效的全局确认弹框。
  unsubscribeLanShareNative = lanShareApi.onNativeChanged((native) => {
    pendingPairingRequest.value = native?.pairingRequests?.[0] || null
  })

  // 视图切换按需加载
  watch(
    activeView,
    async (view) => {
      try {
        if (view === "sessions") {
          updateState(await appApi.ensureSessionsReady())
        } else if (view === "tools") {
          updateState(await appApi.ensureToolsReady())
        } else if (view === "skills") {
          updateState(await appApi.ensureSkillsReady())
          await loadSkillTrash()
        }
      } catch (error) {
        showErrorMessage(error)
      }
    },
    { immediate: !isQuickSwitchPanel }
  )

  unsubscribeUpdate = appApi.onUpdateStatus(applyUpdateStatus)
  appApi
    .getUpdateStatus()
    .then((status) => {
      // 初始快照可能迟于更新事件返回，不能覆盖已推送的新版本或正在进行的操作。
      if (updateDialog.phase === "idle") applyUpdateStatus(status)
    })
    .catch(() => {})
  unsubscribeClose = appApi.onCloseRequested(() => {
    closeRemember.value = false
    showCloseConfirm.value = true
  })
})

onBeforeUnmount(() => {
  window.removeEventListener("storage", handleStoredThemeChange)
  unsubscribeTool?.()
  unsubscribeScreenshotError?.()

  if (typeof unsubscribe === "function") {
    unsubscribe()
  }

  if (typeof unsubscribeClose === "function") {
    unsubscribeClose()
  }

  if (typeof unsubscribeUpdate === "function") {
    unsubscribeUpdate()
  }

  if (typeof unsubscribeLanShare === "function") {
    unsubscribeLanShare()
  }
  unsubscribeLanShareNative?.()

  if (isQuickSwitchPanel) {
    document.documentElement.classList.remove("quick-switch-html")
    document.body.classList.remove("quick-switch-body")
  }
})
</script>

<style scoped lang="less">
.tool-window {
  width: 125vw;
  height: 125vh;
  padding: 14px;
  overflow: hidden;
  background: var(--color-page);
  transform: scale(0.8);
  transform-origin: left top;
  &.assistant-tool-window {
    padding: 0;
  }
}

:global(html.quick-switch-html),
:global(html.quick-switch-html body),
:global(html.quick-switch-html #app) {
  background: transparent;
}

:global(html.quick-switch-html .app-message) {
  top: 34px;
  right: 8px;
  left: 8px;
  width: auto;
  gap: 5px;
  transform: none;
}

:global(html.quick-switch-html .app-message__item) {
  padding: 6px 8px;
  border-radius: 6px;
  box-shadow: 0 6px 14px rgba(34, 56, 83, 0.12);
  font-size: var(--font-size-xs);
  line-height: 1.25;
}

.app-shell {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  width: 125vw;
  height: 125vh;
  min-height: 0;
  transform: scale(0.8);
  transform-origin: left top;

  &__main {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex-direction: column;
    padding: 18px;
    gap: 14px;
    background: var(--color-page);
  }

  &__content {
    flex: 1;
    min-height: 0;
    // overflow: auto;
    padding-right: 6px;
  }

  &__content--locked {
    overflow: hidden;
  }

  &__placeholder {
    display: grid;
    min-height: 520px;
    place-items: center;
    border: 1px dashed var(--color-line-strong);
    border-radius: 8px;
    background: var(--color-panel);
    padding: 32px;
    text-align: center;
  }

  &__placeholder h1 {
    margin: 0 0 12px;
    font-size: var(--font-size-xl);
  }

  &__placeholder p {
    max-width: 680px;
    margin: 0 0 18px;
    color: var(--color-text-muted);
    line-height: 1.7;
  }
}

.app-shell.app-shell--tool-workspace {
  grid-template-columns: minmax(0, 1fr);

  .app-shell__main {
    padding: 12px;
  }

  &[data-active-view="assistant"] {
    .app-shell__main,
    .app-shell__content {
      padding: 0;
      overflow: hidden;
    }

    .app-shell__content {
      display: flex;
      flex-direction: column;
    }
  }
}

.status-button {
  height: 40px;
  padding: 0 16px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel-soft);
  color: var(--color-primary);
  cursor: pointer;

  &:hover {
    border-color: var(--color-line-strong);
    background: var(--color-primary-soft);
  }

  &:disabled {
    cursor: not-allowed;
    opacity: 0.52;
  }
}

.cloud-restore-progress {
  :deep(.base-modal__panel) {
    width: min(440px, 100%);
  }

  .cloud-restore-stage,
  .cloud-restore-size {
    margin: 8px 0;
    color: var(--color-text-muted);
    font-size: var(--font-size-base);
  }

  .cloud-restore-meter {
    width: 100%;
    height: 8px;
    accent-color: var(--color-primary-solid);
  }

  .cloud-restore-actions {
    display: flex;
    justify-content: flex-end;
    margin-top: 16px;

    .cloud-restore-cancel {
      min-height: 34px;
      padding: 0 14px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel);
      color: var(--color-text);
      cursor: pointer;

      &:disabled {
        opacity: 0.5;
        cursor: default;
      }
    }
  }
}

.cloud-backup-modal {
  display: flex;
  height: min(680px, calc(100vh - 180px));
  min-height: 0;
  flex-direction: column;
  gap: 12px;

  &__summary {
    display: flex;
    gap: 8px;
    color: var(--color-text-muted);
    font-size: var(--font-size-base);
  }

  &__summary span:not([data-emphasis]) {
    padding: 4px 8px;
    border-radius: 999px;
    background: var(--color-primary-soft);
  }

  &__body {
    display: grid;
    flex: 1;
    min-height: 0;
    grid-template-columns: 300px minmax(0, 1fr);
    gap: 12px;
  }

  &__list {
    display: flex;
    min-height: 0;
    flex-direction: column;
    gap: 8px;
    overflow: auto;
    padding-right: 4px;
  }

  &__entry {
    display: flex;
    min-height: 58px;
    flex-direction: column;
    align-items: flex-start;
    justify-content: center;
    gap: 3px;
    padding: 9px 10px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel-soft);
    color: var(--color-text);
    cursor: pointer;
    text-align: left;
  }

  &__entry--active {
    border-color: var(--color-info-line);
    background: var(--color-primary-soft);
  }

  &__entry [data-emphasis] {
    font-size: var(--font-size-sm);
  }

  &__entry span:not([data-emphasis]) {
    width: 100%;
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    line-height: 1.35;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  &__content {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex-direction: column;
    overflow: hidden;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
  }

  &__head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 12px;
    padding: 12px;
    border-bottom: 1px solid var(--color-line);
    background: var(--color-panel-soft);
  }

  &__head div {
    display: flex;
    min-width: 0;
    flex-direction: column;
    gap: 3px;
  }

  &__head [data-emphasis] {
    color: var(--color-text);
    font-size: var(--font-size-base);
  }

  &__head span:not([data-emphasis]) {
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    line-height: 1.35;
    word-break: break-all;
  }

  &__head small {
    flex: none;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
  }

  &__content pre {
    flex: 1;
    min-height: 0;
    overflow: auto;
    margin: 0;
    padding: 12px;
    color: var(--color-text);
    font-family: "JetBrains Mono", "Consolas", monospace;
    font-size: var(--font-size-sm);
    line-height: 1.55;
    white-space: pre-wrap;
    word-break: break-word;
  }
}

.close-confirm {
  position: fixed;
  inset: 0;
  z-index: 80;
  display: grid;
  place-items: center;
  padding: 24px;

  &__overlay {
    position: absolute;
    inset: 0;
    background: rgba(15, 23, 42, 0.28);
    backdrop-filter: blur(2px);
  }

  &__panel {
    position: relative;
    width: 520px;
    overflow: hidden;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    box-shadow: 0 18px 48px rgba(15, 23, 42, 0.2);
  }

  &__header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 14px;
    padding: 18px 18px 12px;
    border-bottom: 1px solid var(--color-line);
  }

  &__header span:not([data-emphasis]) {
    display: block;
    margin-bottom: 5px;
    color: var(--color-text-soft);
    font-size: var(--font-size-xs);
    letter-spacing: 0.12em;
    line-height: 1;
    text-transform: uppercase;
  }

  &__header h2 {
    margin: 0;
    color: var(--color-text);
    font-size: var(--font-size-lg);
    line-height: 1.25;
  }

  &__icon-button {
    display: grid;
    width: 30px;
    height: 30px;
    place-items: center;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    cursor: pointer;
  }

  &__icon-button:hover {
    border-color: var(--color-line-strong);
    background: var(--color-panel-soft);
    color: var(--color-text);
  }

  &__body {
    display: flex;
    gap: 14px;
    padding: 18px;
  }

  &__mark {
    display: grid;
    width: 44px;
    height: 44px;
    flex: 0 0 auto;
    place-items: center;
    border: 1px solid var(--color-info-line);
    border-radius: 8px;
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }

  &__copy {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    padding-top: 2px;
  }

  &__copy [data-emphasis] {
    color: var(--color-primary);
    font-size: var(--font-size-lg);
    line-height: 1.35;
  }

  &__copy span:not([data-emphasis]) {
    color: var(--color-text-muted);
    font-size: var(--font-size-base);
    line-height: 1.6;
  }

  &__footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 14px;
    padding: 12px 18px;
    border-top: 1px solid var(--color-line);
    background: var(--color-panel-soft);
  }

  &__remember {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--color-text-muted);
    cursor: pointer;
    font-size: var(--font-size-sm);
  }

  &__remember input {
    width: 15px;
    height: 15px;
    margin: 0;
    accent-color: var(--color-primary);
  }

  &__actions {
    display: flex;
    gap: 8px;
  }

  &__button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--color-line);
    border-radius: 7px;
    background: var(--color-panel);
    color: var(--color-primary);
    cursor: pointer;
    font-size: var(--font-size-sm);
  }

  &__button:hover {
    border-color: var(--color-line-strong);
    background: var(--color-panel-soft);
  }

  &__button--primary {
    border-color: var(--color-primary);
    background: var(--color-primary-solid);
    color: #ffffff;
  }

  &__button--primary:hover {
    border-color: var(--color-primary);
    background: var(--color-primary-solid);
  }
}
</style>
