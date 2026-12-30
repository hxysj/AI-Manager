<template>
  <section class="service-center">
    <header class="provider-toolbar">
      <div class="provider-tabs" aria-label="Agent 与服务商">
        <button
          v-for="item in providerTabs"
          :key="item.id"
          class="provider-tab"
          :class="{ 'provider-tab-active': providerTab === item.id }"
          type="button"
          :aria-pressed="providerTab === item.id"
          @click="providerTab = item.id"
        >
          <component :is="item.icon" :size="17" />
          {{ item.label }}
        </button>
      </div>
      <ThemeSlot
        name="page.accent"
        :context="{ viewId: 'providers', align: 'end' }"
      />
      <div class="toolbar-actions">
        <button
          v-if="providerTab !== 'agents'"
          class="toolbar-button"
          :class="{ 'toolbar-button-selected': showDisabledItems }"
          type="button"
          :title="showDisabledItems ? '隐藏停用项' : '显示停用项'"
          :aria-label="`${showDisabledItems ? '隐藏停用项' : '显示停用项'}，共 ${disabledProviderCount} 项`"
          :aria-pressed="showDisabledItems"
          @click="showDisabledItems = !showDisabledItems"
        >
          <Eye v-if="showDisabledItems" :size="17" />
          <EyeOff v-else :size="17" />
          <span v-if="disabledProviderCount" class="toolbar-count">
            {{ disabledProviderCount }}
          </span>
        </button>
        <button
          class="toolbar-button"
          type="button"
          title="刷新列表"
          aria-label="刷新列表"
          :disabled="busy"
          @click="refresh(true)"
        >
          <RefreshCw :size="17" />
        </button>
        <button
          class="toolbar-button"
          type="button"
          title="网关与 Agent 管理"
          aria-label="网关与 Agent 管理"
          @click="openGatewayManager()"
        >
          <Server :size="18" />
        </button>
        <button
          v-if="providerTab !== 'agents'"
          class="toolbar-button toolbar-add"
          type="button"
          title="新增服务商"
          aria-label="新增服务商"
          :disabled="busy"
          @click="showCreateOptions = true"
        >
          <Plus :size="22" />
        </button>
      </div>
    </header>

    <div v-if="providerTab === 'agents'" class="agent-list">
      <article v-for="agent in agentCards" :key="agent.id" class="agent-card">
        <span class="agent-avatar">
          <AiIcon
            v-if="agent.icon"
            class="agent-icon"
            :name="agent.icon"
            :alt="agent.label || agentLabel(agent.id)"
          />
          <Bot v-else :size="24" />
        </span>
        <div class="agent-main">
          <div class="agent-heading">
            <span class="agent-name" data-emphasis>{{
              agent.label || agentLabel(agent.id)
            }}</span>
            <span class="agent-version">{{
              agent.installed ? agent.version || "已检测" : "未检测到安装"
            }}</span>
          </div>
          <span class="agent-source">
            <span
              v-if="
                agent.nativeLogin
                  ? agent.nativeKind === 'workbuddy'
                    ? Boolean(agent.loggedIn)
                    : antigravityLastAccount(agent.id)
                  : currentAgentInstance(agent.id)
              "
              class="agent-source-dot"
            ></span>
            {{
              agent.nativeLogin
                ? nativeClientCurrentSource(agent)
                : currentAgentSource(agent.id)
            }}
          </span>
          <span
            v-if="agent.configPath"
            class="agent-path"
            :title="agent.configPath"
          >
            {{ agent.configPath }}
          </span>
        </div>
        <div v-if="!agent.nativeLogin" class="agent-actions">
          <div class="quick-switch-wrap" @click.stop>
            <button
              class="agent-switch-trigger"
              :class="{
                'agent-switch-trigger-active': Boolean(
                  currentAgentProvider(agent.id)
                ),
                'agent-switch-trigger-open': openQuickSwitchAgentId === agent.id
              }"
              type="button"
              :aria-expanded="openQuickSwitchAgentId === agent.id"
              :aria-label="`切换 ${agent.label || agentLabel(agent.id)} 使用来源`"
              :disabled="busy || !agent.installed || isAgentSwitching(agent.id)"
              @click="toggleQuickSwitch(agent.id)"
            >
              <RefreshCw
                v-if="isAgentSwitching(agent.id)"
                class="switch-spinning"
                :size="15"
              />
              <AiIcon
                v-else-if="currentAgentProvider(agent.id)?.icon"
                class="switch-trigger-icon"
                :name="currentAgentProvider(agent.id).icon"
                :alt="providerDisplayName(currentAgentProvider(agent.id))"
              />
              <ShieldCheck
                v-else-if="
                  currentAgentProvider(agent.id)?.kind === 'codex_account'
                "
                :size="15"
              />
              <span class="switch-trigger-label">{{
                isAgentSwitching(agent.id)
                  ? "切换中…"
                  : currentAgentProvider(agent.id)
                    ? providerDisplayName(currentAgentProvider(agent.id))
                    : "选择服务商"
              }}</span>
              <ChevronDown class="switch-trigger-arrow" :size="15" />
            </button>
            <div
              v-if="openQuickSwitchAgentId === agent.id"
              class="switch-popover"
              role="menu"
              :aria-label="`${agent.label || agentLabel(agent.id)} 可用来源`"
            >
              <div v-if="totalSourceCount >= 5" class="switch-search">
                <Search :size="14" class="switch-search-icon" />
                <input
                  v-model.trim="quickSwitchSearch"
                  class="switch-search-input"
                  type="text"
                  placeholder="搜索服务商或账号…"
                  @click.stop
                />
              </div>
              <div class="switch-popover-list">
                <div
                  v-for="group in filteredSourceGroups"
                  :key="group.kind"
                  class="switch-group"
                >
                  <span class="switch-group-label">{{ group.label }}</span>
                  <button
                    v-for="provider in group.providers"
                    :key="provider.id"
                    class="switch-option"
                    :class="{
                      'switch-option-active':
                        currentAgentInstance(agent.id)?.providerId ===
                        provider.id
                    }"
                    type="button"
                    role="menuitem"
                    :disabled="!provider.hasCredential"
                    @click="quickSwitchAgent(agent, provider)"
                  >
                    <AiIcon
                      v-if="provider.icon"
                      class="switch-option-icon"
                      :name="provider.icon"
                      :alt="providerDisplayName(provider)"
                    />
                    <ShieldCheck
                      v-else-if="provider.kind === 'codex_account'"
                      :size="15"
                      class="switch-option-fallback"
                    />
                    <Server v-else :size="15" class="switch-option-fallback" />
                    <span class="switch-option-name">{{
                      providerDisplayName(provider)
                    }}</span>
                    <span
                      v-if="!provider.hasCredential"
                      class="switch-option-badge switch-option-badge-muted"
                      >待配置</span
                    >
                    <span
                      v-else-if="providerQuotaBadge(provider)"
                      class="switch-option-badge"
                      :class="`switch-option-badge-${providerQuotaBadge(provider).tone}`"
                      >{{ providerQuotaBadge(provider).label }}</span
                    >
                    <Check
                      v-if="
                        currentAgentInstance(agent.id)?.providerId ===
                        provider.id
                      "
                      class="switch-option-check"
                      :size="15"
                    />
                  </button>
                </div>
                <p v-if="!filteredSourceGroups.length" class="switch-empty">
                  {{
                    quickSwitchSearch
                      ? "未找到匹配来源"
                      : "暂无可用服务商或账号"
                  }}
                </p>
              </div>
              <div
                v-if="currentAgentInstance(agent.id)"
                class="switch-popover-footer"
              >
                <button
                  class="switch-option switch-option-danger"
                  type="button"
                  role="menuitem"
                  @click="quickSwitchAgent(agent, null)"
                >
                  <Power :size="14" />
                  <span>停止使用，恢复原有配置</span>
                </button>
              </div>
            </div>
          </div>
          <button
            class="agent-settings-button"
            type="button"
            title="详细配置与模型设置"
            :aria-label="`配置 ${agent.label || agentLabel(agent.id)} 模型与高级选项`"
            :disabled="busy || !agent.installed || isAgentSwitching(agent.id)"
            @click="openAgentConfig(agent)"
          >
            <Settings2 :size="16" />
          </button>
        </div>
        <button
          v-else
          class="agent-config-button"
          type="button"
          :aria-label="`配置 ${agent.label || agentLabel(agent.id)}`"
          :disabled="busy || !agent.installed"
          @click="openNativeClientConfig(agent)"
        >
          <Settings2 :size="16" />
          切换账号
          <ChevronRight :size="15" />
        </button>
      </article>
      <div v-if="!agentCards.length" class="provider-empty">
        尚未检测到 Codex、Claude Code 或 Claude Desktop，请安装后刷新。
      </div>
    </div>

    <div v-else class="provider-list">
      <p v-if="loginState?.status === 'pending'" class="notice">
        官方登录进行中：{{ loginState.message }}
        <button class="btn" :disabled="busy" @click="perform('cancel-login')">
          取消登录
        </button>
      </p>
      <article
        v-for="provider in visibleProviders"
        :key="provider.id"
        class="provider-card"
        :class="{
          'provider-card-disabled': !provider.enabled,
          'provider-card-error': officialAccountIssues[provider.id]
        }"
      >
        <span class="provider-avatar">
          <AiIcon
            v-if="provider.icon"
            :name="provider.icon"
            class="provider-avatar-icon"
            :alt="`${providerDisplayName(provider)} 图标`"
          />
          <ShieldCheck
            v-else-if="provider.kind === 'codex_account'"
            :size="18"
          />
          <template v-else>{{
            providerDisplayName(provider).slice(0, 1) || "AI"
          }}</template>
        </span>
        <div class="provider-main">
          <div class="provider-title">
            <span
              class="provider-name"
              data-emphasis
              :title="providerDisplayName(provider)"
            >
              {{ providerDisplayName(provider) }}
            </span>
            <span
              v-for="agent in providerRunningAgents(provider.id)"
              :key="agent"
              class="running-agent-tag"
              :title="`${agentLabel(agent)} 正在使用此服务商`"
            >
              <span class="running-agent-dot"></span>
              {{ agentLabel(agent) }}
            </span>
            <span
              class="provider-tag"
              :class="{
                'provider-gpt-tag': provider.kind === 'codex_account',
                'provider-google-tag': provider.kind === 'google_account',
                'provider-workbuddy-tag': provider.kind === 'workbuddy_acp'
              }"
            >
              {{
                provider.kind === "codex_account"
                  ? "GPT 官方账号"
                  : provider.kind === "google_account"
                    ? "Google 账号"
                    : provider.kind === "workbuddy_acp"
                      ? "WorkBuddy ACP"
                      : provider.upstreamProtocol === "chat"
                        ? "Chat"
                        : provider.upstreamProtocol === "anthropic"
                          ? "Anthropic"
                          : "Responses"
              }}
            </span>
            <span
              v-if="provider.kind === 'google_account'"
              class="provider-tag"
              >{{
                googleAccount(provider.id)?.metadata?.authProvider === "agy_cli"
                  ? "统一登录"
                  : "待重新授权"
              }}</span
            >
            <span
              v-if="provider.kind === 'workbuddy_acp'"
              class="provider-tag"
              >{{
                workbuddyAccount(provider.id)?.domain === "workbuddy_ai"
                  ? "国际版"
                  : "国内版"
              }}</span
            >
            <span
              v-if="provider.kind !== 'api' && providerPlanLabel(provider)"
              class="provider-tag provider-plan-tag"
              >{{ providerPlanLabel(provider) }}</span
            >
            <span v-if="!provider.enabled" class="provider-tag disabled-tag"
              >已禁用</span
            >
            <span
              v-if="!provider.hasCredential"
              class="provider-tag missing-tag"
              >待配置凭据</span
            >
          </div>
          <span
            v-if="provider.note"
            class="provider-note"
            :title="provider.note"
            >{{ provider.note }}</span
          >
          <p
            v-if="officialAccountIssues[provider.id]"
            class="provider-account-error"
            role="status"
          >
            <Info :size="15" />{{ officialAccountIssues[provider.id].message }}
          </p>
          <span
            v-if="provider.kind === 'api'"
            class="provider-url"
            :title="provider.baseUrl"
          >
            {{ provider.baseUrl }}
          </span>
          <template v-if="officialQuotaGroups[provider.id]?.length">
            <template
              v-for="group in officialQuotaGroups[provider.id]"
              :key="group.id"
            >
              <span v-if="group.name" class="quota-group-name">{{
                group.name
              }}</span>
              <div class="quota-list">
                <div
                  v-for="quota in group.windows"
                  :key="quota.id"
                  class="quota-item"
                  :class="{
                    'quota-warning':
                      quota.remaining != null && quota.remaining < 30,
                    'quota-danger':
                      quota.remaining != null && quota.remaining < 10,
                    'quota-unknown': quota.remaining == null,
                    'quota-refreshing': refreshingQuotaIds.has(provider.id)
                  }"
                  :title="
                    quota.resetAt
                      ? `重置时间：${formatTime(quota.resetAt)}`
                      : '重置时间未知'
                  "
                >
                  <div class="quota-heading">
                    <span class="quota-icon"></span>
                    <span class="quota-name">{{ quota.name }}</span>
                  </div>
                  <div
                    class="quota-track"
                    :aria-busy="refreshingQuotaIds.has(provider.id)"
                    role="progressbar"
                    :aria-label="`${group.name ? `${group.name} · ` : ''}${quota.name}剩余额度`"
                    :aria-valuenow="quota.remaining ?? undefined"
                    :aria-valuetext="
                      quota.remaining == null
                        ? '额度未知'
                        : `${quota.remaining}%`
                    "
                    :aria-valuemin="0"
                    :aria-valuemax="100"
                  >
                    <span
                      class="quota-fill"
                      :style="{ width: `${quota.remaining ?? 0}%` }"
                    ></span>
                  </div>
                  <div class="quota-meta">
                    <span class="quota-value">{{
                      quota.remaining == null ? "未知" : `${quota.remaining}%`
                    }}</span>
                    <span aria-hidden="true">·</span>
                    <span class="quota-reset">{{
                      formatResetCountdown(quota.resetAt)
                    }}</span>
                  </div>
                </div>
              </div>
            </template>
          </template>
          <span
            v-else-if="
              provider.kind === 'google_account' &&
              provider.enabled &&
              provider.hasCredential &&
              (refreshingQuotaIds.has(provider.id) ||
                !officialAccountIssues[provider.id])
            "
            class="provider-meta quota-status"
            role="status"
          >
            <span
              v-if="refreshingQuotaIds.has(provider.id)"
              class="quota-placeholder"
              aria-hidden="true"
            ></span>
            {{
              refreshingQuotaIds.has(provider.id)
                ? "正在获取分组额度…"
                : "暂无分组额度"
            }}
          </span>
          <span
            v-else-if="provider.kind === 'workbuddy_acp'"
            class="provider-meta"
          >
            {{ workbuddyQuotaSummary(provider.id) }}
          </span>
          <span v-if="provider.kind === 'api'" class="provider-meta">
            {{ providerModels(provider.id).length }} 个模型
          </span>
        </div>
        <div class="provider-actions">
          <button
            v-if="officialAccountIssues[provider.id]?.requiresReauth"
            class="btn provider-reauth-button"
            type="button"
            :disabled="busy"
            @click="openOfficialLogin(provider)"
          >
            <LogIn :size="15" />重新授权
          </button>
          <div
            v-if="
              provider.enabled &&
              provider.hasCredential &&
              !officialAccountIssues[provider.id]?.requiresReauth &&
              detectedAgents.length
            "
            class="quick-apply-wrap"
            @click.stop
          >
            <button
              class="btn provider-apply-button"
              type="button"
              :aria-expanded="openApplyProviderId === provider.id"
              :disabled="busy"
              @click="toggleApplyMenu(provider.id)"
            >
              <Bot :size="15" />
              应用到
              <ChevronDown :size="14" />
            </button>
            <div
              v-if="openApplyProviderId === provider.id"
              class="apply-popover"
              role="menu"
              :aria-label="`将 ${providerDisplayName(provider)} 应用到 Agent`"
            >
              <button
                v-for="agent in detectedAgents"
                :key="agent.id"
                class="switch-option"
                :class="{
                  'switch-option-active':
                    currentAgentInstance(agent.id)?.providerId === provider.id
                }"
                type="button"
                role="menuitem"
                :disabled="isAgentSwitching(agent.id)"
                @click="quickSwitchAgent(agent, provider)"
              >
                <AiIcon
                  v-if="agent.icon"
                  class="switch-option-icon"
                  :name="agent.icon"
                  :alt="agent.label || agentLabel(agent.id)"
                />
                <Bot v-else :size="15" class="switch-option-fallback" />
                <span class="switch-option-name">{{
                  agent.label || agentLabel(agent.id)
                }}</span>
                <span
                  v-if="
                    currentAgentInstance(agent.id)?.providerId === provider.id
                  "
                  class="switch-option-badge switch-option-badge-success"
                  >使用中</span
                >
              </button>
            </div>
          </div>
          <div class="icon-actions">
            <button
              v-if="provider.kind !== 'api'"
              class="icon-button"
              :class="{
                'icon-button-refreshing':
                  provider.kind !== 'google_account' &&
                  refreshingQuotaIds.has(provider.id)
              }"
              type="button"
              :title="
                refreshingQuotaIds.has(provider.id) ? '刷新中…' : '刷新额度'
              "
              :aria-label="
                refreshingQuotaIds.has(provider.id) ? '刷新中…' : '刷新额度'
              "
              :aria-busy="refreshingQuotaIds.has(provider.id)"
              :disabled="
                busy ||
                !provider.enabled ||
                !provider.hasCredential ||
                officialAccountIssues[provider.id]?.requiresReauth ||
                refreshingQuotaIds.has(provider.id)
              "
              @click="refreshQuota(provider)"
            >
              <RefreshCw class="quota-refresh-icon" :size="16" />
            </button>
            <button
              class="icon-button"
              type="button"
              title="查看详情"
              aria-label="查看详情"
              @click="openProviderDetail(provider)"
            >
              <Eye :size="16" />
            </button>
            <button
              v-if="provider.kind === 'api'"
              class="icon-button"
              type="button"
              title="管理 API Key"
              aria-label="管理 API Key"
              @click="openProviderDetail(provider, 'keys')"
            >
              <KeyRound :size="16" />
            </button>
            <button
              class="icon-button"
              type="button"
              title="编辑服务商"
              aria-label="编辑服务商"
              :disabled="busy"
              @click="editProvider(provider)"
            >
              <SquarePen :size="16" />
            </button>
            <button
              class="icon-button icon-warning"
              type="button"
              :title="provider.enabled ? '停用服务商' : '恢复可用'"
              :aria-label="provider.enabled ? '停用服务商' : '恢复可用'"
              :disabled="busy"
              @click="toggleProviderEnabled(provider)"
            >
              <Ban v-if="provider.enabled" :size="16" />
              <RefreshCw v-else :size="16" />
            </button>
            <button
              class="icon-button icon-danger"
              type="button"
              title="删除服务商"
              aria-label="删除服务商"
              :disabled="busy"
              @click="deleteProvider = provider"
            >
              <Trash2 :size="16" />
            </button>
          </div>
        </div>
      </article>
      <template v-if="providerTab === 'codex_account'">
        <WorkBuddyOfficialCard
          v-for="acc in wbAccounts"
          :key="acc.id"
          :account="acc"
          :busy="wbBusyId === acc.id"
          :refreshing="wbRefreshingIds.has(acc.id)"
          :gateway-provider="wbGatewayProviderForAccount(acc.id)"
          :detected-agents="detectedAgents"
          :running-agents="wbRunningAgentsForAccount(acc.id)"
          :active-agent-ids="wbActiveAgentIdsForAccount(acc.id)"
          :switching-agents="switchingAgents"
          :apply-open="
            openApplyProviderId === wbGatewayProviderForAccount(acc.id)?.id
          "
          @checkin="handleWorkBuddyCheckin"
          @config-checkin="wbCheckinAccount = $event"
          @refresh-quota="handleWorkBuddyRefreshQuota"
          @view-quota="wbQuotaAccount = $event"
          @refresh-token="handleWorkBuddyRefreshToken"
          @reauth="openWorkBuddyReauth"
          @edit-tags="wbTagsAccount = $event"
          @toggle-apply="toggleApplyMenu"
          @apply-agent="quickSwitchAgent($event.agent, $event.provider)"
          @delete="handleWorkBuddyDelete"
        />
      </template>
      <div
        v-if="
          !visibleProviders.length &&
          !(providerTab === 'codex_account' && wbAccounts.length)
        "
        class="provider-empty"
      >
        <span>{{
          disabledProviderCount && !showDisabledItems
            ? "当前服务商均已禁用，可点击右上角显示禁用项。"
            : "暂无服务商，点击右上角新增。"
        }}</span>
      </div>
    </div>

    <BaseModal
      v-if="detailProvider"
      class="provider-detail-modal"
      :title="providerDisplayName(detailProvider)"
      description=""
      @close="detailProviderId = ''"
    >
      <div class="provider-detail">
        <div class="detail-tabs">
          <button
            v-for="item in detailTabs"
            :key="item.id"
            class="detail-tab"
            :class="{ 'detail-tab-active': detailTab === item.id }"
            type="button"
            @click="detailTab = item.id"
          >
            {{ item.label }}
          </button>
        </div>
        <template v-if="detailTab === 'overview'">
          <ServiceOfficialAccountOverview
            v-if="detailProvider.kind !== 'api'"
            :provider="detailProvider"
            :display-name="providerDisplayName(detailProvider)"
            :account="
              detailProvider.kind === 'google_account'
                ? googleAccount(detailProvider.id)
                : detailProvider.kind === 'workbuddy_acp'
                  ? workbuddyAccount(detailProvider.id)
                  : providerAccount(detailProvider.id)
            "
            :quota-windows="quotaWindows(detailProvider)"
            :running-agents="
              providerRunningAgents(detailProvider.id).map(agentLabel)
            "
            :busy="busy"
            :refreshing="refreshingQuotaIds.has(detailProvider.id)"
            :issue="officialAccountIssues[detailProvider.id]"
            :login-disabled="false"
            @refresh="refreshQuota(detailProvider)"
            @login="openOfficialLogin(detailProvider)"
            @import="openOfficialLogin(detailProvider, 'auth')"
            @manage="openGatewayManager(detailProvider)"
            @edit="editProvider(detailProvider)"
          />
          <ServiceProviderOverview
            v-else
            :provider="detailProvider"
            :models="providerModels(detailProvider.id)"
            :keys="
              data.keys.filter((item) => item.providerId === detailProvider.id)
            "
            :running-agents="
              providerRunningAgents(detailProvider.id).map(agentLabel)
            "
            :busy="busy"
            @fetch="
              perform('fetch-models', {
                providerId: detailProvider.id,
                agentVersion: agentVersion('codex')
              })
            "
            @edit="editProvider(detailProvider)"
            @keys="detailTab = 'keys'"
            @manage="openGatewayManager(detailProvider)"
          />
        </template>
        <section v-else-if="detailTab === 'keys'" class="detail-panel">
          <header class="detail-panel-heading">
            <div class="detail-panel-title">
              <span class="detail-panel-icon"><KeyRound :size="21" /></span>
              <div class="detail-panel-copy">
                <h3 class="detail-panel-name">API Key</h3>
                <p class="detail-panel-caption">
                  共 {{ detailKeys.length }} 个 · 可用
                  {{
                    detailKeys.filter((key) => key.status === "active").length
                  }}
                  个
                </p>
              </div>
            </div>
            <button
              v-if="detailKeys.length"
              class="btn btn-primary"
              type="button"
              :disabled="busy"
              @click="editProvider(detailProvider)"
            >
              <Plus :size="14" />添加 / 更新 Key
            </button>
          </header>
          <div
            class="detail-panel-body"
            :class="{ 'detail-panel-body-empty': !detailKeys.length }"
          >
            <table v-if="detailKeys.length" class="detail-key-table">
              <thead class="detail-key-head">
                <tr class="detail-key-row">
                  <th class="detail-key-cell detail-key-identity" scope="col">
                    名称
                  </th>
                  <th class="detail-key-cell" scope="col">Key 指纹</th>
                  <th class="detail-key-cell" scope="col">可用模型</th>
                  <th class="detail-key-cell detail-key-state" scope="col">
                    状态
                  </th>
                  <th class="detail-key-cell detail-key-actions" scope="col">
                    操作
                  </th>
                </tr>
              </thead>
              <tbody class="detail-key-body">
                <tr
                  v-for="key in detailKeys"
                  :key="key.id"
                  class="detail-key-row"
                  :class="{
                    'detail-key-current':
                      key.isActive && key.status === 'active'
                  }"
                >
                  <td class="detail-key-cell detail-key-identity">
                    <span class="detail-key-name">{{
                      key.name || key.logicalId || "未命名 Key"
                    }}</span>
                    <span
                      v-if="key.name && key.logicalId !== key.name"
                      class="detail-key-secondary"
                      >{{ key.logicalId }}</span
                    >
                    <span v-if="key.note" class="detail-key-secondary">{{
                      key.note
                    }}</span>
                  </td>
                  <td class="detail-key-cell">
                    <code class="detail-key-fingerprint">{{
                      key.fingerprint || "未记录"
                    }}</code>
                  </td>
                  <td class="detail-key-cell">
                    {{
                      key.modelCount == null ? "待获取" : `${key.modelCount} 个`
                    }}
                  </td>
                  <td class="detail-key-cell detail-key-state">
                    <span
                      class="detail-status"
                      :class="{
                        'detail-status-success':
                          key.isActive && key.status === 'active',
                        'detail-status-warning': key.status === 'unreadable'
                      }"
                    >
                      <span class="detail-status-dot"></span
                      >{{
                        key.isActive && key.status === "active"
                          ? "使用中"
                          : keyStatusLabels[key.status] || key.status || "未知"
                      }}
                    </span>
                  </td>
                  <td class="detail-key-cell detail-key-actions">
                    <div class="detail-key-buttons">
                      <button
                        class="btn"
                        type="button"
                        :disabled="
                          busy || key.isActive || key.status !== 'active'
                        "
                        @click="
                          perform('key-select', {
                            id: key.id,
                            providerId: detailProvider.id
                          })
                        "
                      >
                        <Check :size="14" />使用此 Key
                      </button>
                      <button
                        class="btn detail-revoke-button"
                        type="button"
                        :disabled="busy || key.status === 'revoked'"
                        @click="
                          perform('key-revoke', {
                            id: key.id,
                            providerId: detailProvider.id
                          })
                        "
                      >
                        <Ban :size="14" />撤销
                      </button>
                    </div>
                  </td>
                </tr>
              </tbody>
            </table>
            <div v-else class="detail-empty" role="status">
              <span class="detail-empty-icon"><KeyRound :size="30" /></span>
              <h3 class="detail-empty-title">尚未添加 API Key</h3>
              <p class="detail-empty-description">
                为此服务商添加 API Key 后，即可用于模型请求。
              </p>
              <button
                class="btn btn-primary"
                type="button"
                :disabled="busy"
                @click="editProvider(detailProvider)"
              >
                <Plus :size="14" />添加 / 更新 Key
              </button>
            </div>
          </div>
          <p class="detail-panel-hint">
            <ShieldCheck :size="14" />仅展示 Key 指纹，完整凭据加密保存。
          </p>
        </section>
        <ServiceOfficialAccountDetail
          v-else-if="detailTab === 'account' && detailProvider.kind !== 'api'"
          :detail="officialAccountDetail"
          :display-name="providerDisplayName(detailProvider)"
          :loading="officialAccountDetailLoading"
          :error="officialAccountDetailError"
          @refresh="loadOfficialAccountDetail(detailProvider.id, true)"
        />
        <section v-else class="detail-panel">
          <header class="detail-panel-heading">
            <div class="detail-panel-title">
              <span class="detail-panel-icon"><Bot :size="21" /></span>
              <div class="detail-panel-copy">
                <h3 class="detail-panel-name">关联 Agent</h3>
                <p class="detail-panel-caption">
                  已关联 {{ detailInstances.length }} 个实例 · 已同步
                  {{
                    detailInstances.filter(
                      (instance) => instance.syncStatus === "synced"
                    ).length
                  }}
                  个
                </p>
              </div>
            </div>
            <button
              class="btn"
              type="button"
              :disabled="busy"
              @click="openGatewayManager(detailProvider)"
            >
              <Server :size="14" />接管记录
            </button>
          </header>
          <div
            class="detail-panel-body"
            :class="{ 'detail-panel-body-empty': !detectedAgents.length }"
          >
            <article
              v-for="agent in detectedAgents"
              :key="agent.id"
              class="detail-agent-card"
            >
              <div class="detail-agent-heading">
                <div class="detail-agent-identity">
                  <span class="detail-agent-avatar">
                    <AiIcon
                      v-if="agentIcons[agent.id]"
                      class="detail-agent-icon"
                      :name="agentIcons[agent.id]"
                      :alt="agent.label || agentLabel(agent.id)"
                    />
                    <Bot v-else :size="22" />
                  </span>
                  <div class="detail-agent-copy">
                    <h3 class="detail-agent-name">
                      {{ agent.label || agentLabel(agent.id) }}
                    </h3>
                    <span class="detail-agent-type">
                      {{
                        detailAgentInstance(agent.id)
                          ? `${agent.version || "已检测"} · 正在使用此服务商`
                          : `当前：${currentAgentSource(agent.id)}`
                      }}
                    </span>
                  </div>
                </div>
                <span
                  v-if="detailAgentInstance(agent.id)"
                  class="detail-status"
                  :class="{
                    'detail-status-success':
                      detailAgentInstance(agent.id).syncStatus === 'synced',
                    'detail-status-warning':
                      detailAgentInstance(agent.id).syncStatus !== 'synced'
                  }"
                >
                  <span class="detail-status-dot"></span
                  >{{
                    syncStatusLabels[
                      detailAgentInstance(agent.id).syncStatus
                    ] ||
                    detailAgentInstance(agent.id).syncStatus ||
                    "未知"
                  }}
                </span>
                <div class="detail-agent-actions">
                  <template v-if="detailAgentInstance(agent.id)">
                    <button
                      class="btn"
                      type="button"
                      :disabled="busy || isAgentSwitching(agent.id)"
                      @click="openAgentConfigFromDetail(agent)"
                    >
                      <Settings2 :size="14" />详细配置
                    </button>
                    <button
                      class="btn"
                      type="button"
                      :disabled="busy || isAgentSwitching(agent.id)"
                      @click="quickSwitchAgent(agent, null)"
                    >
                      <Power :size="14" />停止使用
                    </button>
                  </template>
                  <button
                    v-else
                    class="btn btn-primary"
                    type="button"
                    :disabled="
                      busy ||
                      isAgentSwitching(agent.id) ||
                      !detailProvider.enabled ||
                      !detailProvider.hasCredential
                    "
                    @click="quickSwitchAgent(agent, detailProvider)"
                  >
                    {{ isAgentSwitching(agent.id) ? "应用中…" : "立即应用" }}
                  </button>
                </div>
              </div>
              <dl
                v-if="detailAgentInstance(agent.id)"
                class="detail-agent-fields"
              >
                <div class="detail-agent-field detail-agent-path">
                  <dt class="detail-agent-label">配置路径</dt>
                  <dd class="detail-agent-value">
                    <code class="detail-agent-config">{{
                      detailAgentInstance(agent.id).configPath
                    }}</code>
                  </dd>
                </div>
                <div class="detail-agent-field">
                  <dt class="detail-agent-label">客户端协议</dt>
                  <dd class="detail-agent-value">
                    {{
                      clientProtocolLabels[
                        detailAgentInstance(agent.id).clientProtocol
                      ] ||
                      detailAgentInstance(agent.id).clientProtocol ||
                      "未记录"
                    }}
                  </dd>
                </div>
                <div class="detail-agent-field">
                  <dt class="detail-agent-label">最近同步</dt>
                  <dd class="detail-agent-value">
                    {{
                      formatDateTime(detailAgentInstance(agent.id).lastSyncedAt)
                    }}
                  </dd>
                </div>
              </dl>
              <p
                v-if="detailAgentInstance(agent.id)?.lastError"
                class="detail-agent-error"
              >
                <Info :size="15" />{{ detailAgentInstance(agent.id).lastError }}
              </p>
            </article>
            <div
              v-if="!detectedAgents.length"
              class="detail-empty"
              role="status"
            >
              <span class="detail-empty-icon"><Bot :size="30" /></span>
              <h3 class="detail-empty-title">未检测到已安装的 Agent</h3>
              <p class="detail-empty-description">
                安装 Codex、Claude Code 或 Claude Desktop
                后刷新即可在此一键应用。
              </p>
            </div>
          </div>
          <p class="detail-panel-hint">
            <Info :size="14" />每个 Agent
            同时使用一个来源，点击立即应用可直接切换生效。
          </p>
        </section>
      </div>
    </BaseModal>

    <CodexAccountLoginModal
      v-if="officialLogin?.kind === 'codex_account'"
      :account="officialLogin.provider"
      :initial-tab="officialLogin.tab"
      :pending="busy"
      :login-state="officialLoginState"
      @login="startOfficialLogin"
      @cancel="cancelOfficialLogin"
      @import-auth="importOfficialAccount"
      @close="closeOfficialLogin"
    />
    <GoogleAccountModal
      v-if="officialLogin?.kind === 'google_account'"
      :provider="officialLogin.provider"
      service-mode
      @created="completeOfficialLogin"
      @close="officialLogin = null"
    />
    <WorkBuddyProviderDialogs
      :login-visible="officialLogin?.kind === 'workbuddy_account'"
      :login-domain="officialLogin?.domain || 'workbuddy'"
      :login-target-id="officialLogin?.targetAccountId || ''"
      :quota-account="wbQuotaAccount"
      :checkin-account="wbCheckinAccount"
      :tags-account="wbTagsAccount"
      @close-login="officialLogin = null"
      @close-quota="wbQuotaAccount = null"
      @close-checkin="wbCheckinAccount = null"
      @close-tags="wbTagsAccount = null"
      @accounts-changed="loadWorkBuddyAccounts"
    />
    <AntigravityRecoveryDialog
      :request="antigravityRecovery.activeRequest.value"
      :resolve-provider="resolveGoogleProviderForModal"
    />

    <ServiceGatewayManager
      v-if="showGatewayManager"
      v-model:provider-id="managerProviderId"
      v-model:tab="gatewayTab"
      :state="data"
      :instances="visibleInstances"
      :agents="detectedAgents"
      :busy="busy"
      :login-state="loginState"
      @close="showGatewayManager = false"
      @refresh="refresh"
      @open-test="openCompatibilityTest"
      @configure-agent="openAgentConfig"
      @detach="perform('detach', { id: $event })"
      @show-backup="showBackup"
      @cancel-login="perform('cancel-login')"
    />

    <BaseModal
      v-if="showCreateOptions"
      title="添加服务商或官方账号"
      description="选择来源类型，账号授权成功后可在 Agent 列表中使用。"
      @close="showCreateOptions = false"
    >
      <div class="create-options">
        <button
          v-for="source in createSources"
          :key="source.kind"
          class="create-option"
          type="button"
          :disabled="busy"
          @click="createSource(source)"
        >
          <AiIcon :name="source.icon" :alt="source.label" class="create-icon" />
          <span class="create-description">
            <span class="create-label">{{ source.label }}</span>
            <span class="create-hint">{{ source.hint }}</span>
          </span>
          <ChevronRight :size="18" />
        </button>
      </div>
    </BaseModal>

    <BaseModal
      v-if="form && editorSection === 'provider'"
      :title="form.id ? '编辑服务商' : '新增服务商'"
      description="配置上游连接、API Key 和模型目录。"
      @close="form = null"
    >
      <form class="provider-form" @submit.prevent="saveProvider">
        <ProviderIconPicker v-model="form.icon" :name="form.name" />
        <div class="form-grid">
          <label class="form-field"
            >名称<input v-model="form.name" class="input" required
          /></label>
          <label class="form-field">
            类型
            <span class="provider-select">
              <select
                v-if="form.kind === 'api'"
                v-model="apiProviderCategory"
                class="input"
              >
                <option value="openai">OpenAI 兼容服务商</option>
                <option value="anthropic">Anthropic 协议服务商</option>
              </select>
              <select v-else v-model="form.kind" class="input" disabled>
                <option value="codex_account">Codex 官方账号</option>
                <option value="google_account">Google 官方账号</option>
                <option value="workbuddy_acp">WorkBuddy ACP</option>
              </select>
              <ChevronDown
                class="provider-select-arrow"
                :size="16"
                aria-hidden="true"
              />
            </span>
          </label>
          <template v-if="form.kind === 'api'">
            <label v-if="apiProviderCategory === 'openai'" class="form-field">
              上游协议
              <span class="provider-select">
                <select v-model="form.upstreamProtocol" class="input">
                  <option value="responses">Responses 原生</option>
                  <option value="chat">Chat Completions</option>
                </select>
                <ChevronDown
                  class="provider-select-arrow"
                  :size="16"
                  aria-hidden="true"
                />
              </span>
            </label>
            <label v-else class="form-field">
              认证方式
              <span class="provider-select">
                <select v-model="form.authMode" class="input">
                  <option value="x-api-key">x-api-key（官方默认）</option>
                  <option value="bearer">Bearer Token</option>
                </select>
                <ChevronDown
                  class="provider-select-arrow"
                  :size="16"
                  aria-hidden="true"
                />
              </span>
            </label>
            <label class="form-field"
              >基础地址<input
                v-model="form.baseUrl"
                class="input"
                :placeholder="
                  form.upstreamProtocol === 'anthropic'
                    ? 'https://api.anthropic.com 或兼容基地址'
                    : 'https://example.com/v1'
                "
                required
            /></label>
            <div class="protocol-hint-row">
              <span class="protocol-endpoint-tag">{{
                form.upstreamProtocol === "anthropic"
                  ? "POST /v1/messages"
                  : form.upstreamProtocol === "chat"
                    ? "POST /v1/chat/completions"
                    : "POST /v1/responses"
              }}</span>
              <span class="protocol-hint-text">{{
                form.upstreamProtocol === "anthropic"
                  ? "自动携带 anthropic-version 并双向转换协议"
                  : form.upstreamProtocol === "chat"
                    ? "按接口路径选择，网关自动转换为 Codex / Claude 协议"
                    : "Codex 原生协议，上游支持时优先选择"
              }}</span>
            </div>
          </template>
          <label class="form-field"
            >代理地址<input
              v-model="form.proxy"
              class="input"
              placeholder="可选，例如 http://127.0.0.1:7890"
          /></label>
          <label class="form-field"
            >备注<input v-model="form.note" class="input"
          /></label>
        </div>
        <section
          v-if="form.kind === 'api'"
          class="provider-key-editor"
          aria-label="API Key"
        >
          <div class="key-editor-header">
            <div class="key-editor-title">
              <KeyRound class="key-editor-icon" :size="15" aria-hidden="true" />
              <span class="key-editor-label">API Key</span>
              <span class="key-editor-count">{{ form.keys.length }} 个</span>
            </div>
            <button
              class="btn key-add-button"
              type="button"
              :disabled="busy"
              @click="addProviderKey"
            >
              <Plus :size="14" />添加 Key
            </button>
          </div>
          <div v-if="form.keys.length" class="key-edit-list">
            <div
              v-for="(key, index) in form.keys"
              :key="key.id || key.draftId"
              class="key-edit-entry"
              :class="{
                'key-edit-entry-active': key.isActive && key.status === 'active'
              }"
            >
              <div class="key-entry-header">
                <div class="key-entry-meta">
                  <span
                    class="key-status-dot"
                    :class="{
                      'key-status-dot-active':
                        key.isActive && key.status === 'active',
                      'key-status-dot-draft': !key.id,
                      'key-status-dot-muted': key.id && key.status !== 'active'
                    }"
                    aria-hidden="true"
                  ></span>
                  <span class="key-entry-name">{{
                    key.name || key.logicalId || `Key ${index + 1}`
                  }}</span>
                  <span
                    class="key-status-badge"
                    :class="{
                      'key-status-badge-active':
                        key.isActive && key.status === 'active',
                      'key-status-badge-draft': !key.id,
                      'key-status-badge-muted':
                        key.id && key.status !== 'active'
                    }"
                  >
                    {{
                      key.isActive && key.status === "active"
                        ? "使用中"
                        : key.id
                          ? keyStatusLabels[key.status] || key.status || "可用"
                          : "待保存"
                    }}
                  </span>
                  <span
                    v-if="key.id && editorKeyModelCount(key.id) != null"
                    class="key-model-badge"
                  >
                    {{ editorKeyModelCount(key.id) }} 个模型
                  </span>
                </div>
                <div class="key-entry-actions">
                  <button
                    v-if="key.id && !key.isActive && key.status === 'active'"
                    class="btn key-use-button"
                    type="button"
                    :disabled="busy || Boolean(switchingKeyId)"
                    :title="
                      hasUnsavedEditorChanges
                        ? '请先保存修改后再切换 Key'
                        : '切换为当前使用的 API Key'
                    "
                    @click="switchEditorActiveKey(key)"
                  >
                    <RefreshCw
                      v-if="switchingKeyId === key.id"
                      class="key-spinning-icon"
                      :size="13"
                    />
                    <Check v-else :size="13" />
                    {{ switchingKeyId === key.id ? "切换中…" : "使用此 Key" }}
                  </button>
                  <button
                    v-if="!key.id"
                    class="btn key-remove-button"
                    type="button"
                    :disabled="busy"
                    @click="form.keys.splice(index, 1)"
                  >
                    <Trash2 :size="13" />移除
                  </button>
                </div>
              </div>
              <div class="key-edit-fields">
                <label class="form-field key-name-field">
                  Key 名称
                  <input
                    v-model.trim="key.name"
                    class="input"
                    :disabled="busy"
                    placeholder="例如：主用 Key"
                    required
                  />
                </label>
                <label class="form-field key-id-field">
                  Key 标识
                  <input
                    v-model.trim="key.logicalId"
                    class="input"
                    :disabled="busy || Boolean(key.id)"
                    placeholder="default"
                    required
                  />
                </label>
                <label class="form-field key-secret-field">
                  密钥
                  <span class="key-secret-control">
                    <input
                      v-model="key.apiKey"
                      :type="isKeySecretVisible(key) ? 'text' : 'password'"
                      class="input key-secret-input"
                      autocomplete="off"
                      autocapitalize="off"
                      spellcheck="false"
                      :disabled="busy"
                      :placeholder="
                        key.id ? '留空保留原密钥' : '请输入 API Key'
                      "
                    />
                    <button
                      class="key-secret-toggle"
                      type="button"
                      :aria-label="
                        isKeySecretVisible(key) ? '隐藏密钥' : '显示密钥'
                      "
                      :title="isKeySecretVisible(key) ? '隐藏密钥' : '显示密钥'"
                      @click="toggleKeyVisibility(key)"
                    >
                      <EyeOff v-if="isKeySecretVisible(key)" :size="14" />
                      <Eye v-else :size="14" />
                    </button>
                  </span>
                </label>
              </div>
            </div>
          </div>
          <div v-else class="key-editor-empty">
            <span class="key-empty-text">尚未添加 API Key</span>
            <button
              class="btn"
              type="button"
              :disabled="busy"
              @click="addProviderKey"
            >
              <Plus :size="14" />添加首个 Key
            </button>
          </div>
        </section>
        <label class="check-field"
          ><input v-model="form.enabled" type="checkbox" />服务商可用</label
        >
        <template v-if="form.kind === 'api'">
          <div class="editor-model-section">
            <ProviderModelListEditor
              :model-value="draftModelNames"
              :title="editorModelCatalogTitle"
              :show-sync-control="false"
              :show-reset="false"
              :disabled="busy || editingActiveKey"
              :loading="fetchingModels"
              @update:model-value="updateDraftModelNames"
              @fetch="fetchEditorModels"
            />
            <div v-if="editingActiveKey" class="editor-inline-notice">
              <Info :size="14" aria-hidden="true" />
              <span class="editor-notice-text"
                >当前 Key 密钥已修改，请先保存配置后再获取模型目录。</span
              >
            </div>
          </div>
        </template>
        <p v-else class="muted">使用官方模型列表</p>
        <p v-if="!form.id" class="muted">
          保存后，到“Agent 列表”中选择此服务商并配置模型。
        </p>
        <details class="advanced-fields">
          <summary>
            {{
              form.kind === "api"
                ? "高级配置：模型详情、请求头与模型别名"
                : "高级配置：请求头与模型别名"
            }}
          </summary>
          <template v-if="form.kind === 'api'">
            <label class="form-field"
              >模型详情 JSON<textarea
                v-model="form.modelsJson"
                class="input code-input"
                rows="8"
                :disabled="busy || editingActiveKey"
                placeholder='["model-name"]'
              ></textarea>
            </label>
            <p class="muted">
              可配置
              displayName、contextWindow、catalog、enabled、currency，以及
              inputPriceMicros、cachedInputPriceMicros、outputPriceMicros。
              价格单位为每百万 Token 的货币微单位。模型价格全部留空或填 null
              时继承 Usage 全局费用；0 表示免费。
            </p>
          </template>
          <label class="form-field"
            >请求头 JSON<textarea
              v-model="form.headersJson"
              class="input code-input"
              rows="3"
            ></textarea>
          </label>
          <label class="form-field"
            >模型别名 JSON<textarea
              v-model="form.routesJson"
              class="input code-input"
              rows="4"
              placeholder='[{"agentType":"claude","clientModelName":"sonnet","modelId":"已有模型ID"}]'
            ></textarea>
          </label>
        </details>
        <div class="form-footer">
          <span
            v-if="form.kind === 'api' && form.id && hasUnsavedEditorChanges"
            class="form-footer-hint"
          >
            有未保存修改
          </span>
          <div class="form-footer-actions">
            <button
              class="btn"
              type="button"
              :disabled="busy"
              @click="form = null"
            >
              取消
            </button>
            <button class="btn btn-primary" type="submit" :disabled="busy">
              {{ !form.id && form.kind !== "api" ? "保存并登录" : "保存配置" }}
            </button>
          </div>
        </div>
      </form>
    </BaseModal>

    <BaseModal
      v-if="agentConfig"
      class="agent-config-modal"
      :title="`配置 ${agentLabel(agentConfig.id)}`"
      description="选择当前使用的服务商或官方账号，保存后应用到此 Agent。"
      role="dialog"
      aria-modal="true"
      :aria-label="`配置 ${agentLabel(agentConfig.id)}`"
      @close="closeAgentConfig"
    >
      <form class="agent-config-form" @submit.prevent="saveAgentConfig">
        <div class="agent-config-body" :aria-busy="busy">
          <ServiceAgentModelFields
            v-model="agentBinding"
            :provider-kind="form?.kind || 'api'"
            :models="availableAgentModels"
            :enableable-models="enableableCodexModels"
            :unavailable-models="unavailableOfficialModels"
            :schema="runtimeConfigSchemas[agentConfig.id] || {}"
            :desktop-routes="data.desktopModelRoutes || []"
            :disabled="busy"
          >
            <template #source>
              <label class="agent-source-field">
                使用来源
                <span class="agent-select">
                  <select
                    v-model="agentProviderId"
                    class="input"
                    :disabled="busy"
                    @change="selectAgentProvider()"
                  >
                    <option value="">停止使用，恢复原有配置</option>
                    <optgroup
                      v-for="group in sourceGroups"
                      :key="group.kind"
                      :label="group.label"
                    >
                      <option
                        v-for="provider in group.providers"
                        :key="provider.id"
                        :value="provider.id"
                        :disabled="!provider.hasCredential"
                      >
                        {{ providerDisplayName(provider)
                        }}{{
                          !provider.hasCredential ? "（待登录或配置凭据）" : ""
                        }}
                      </option>
                    </optgroup>
                  </select>
                  <ChevronDown
                    class="agent-select-arrow"
                    :size="16"
                    aria-hidden="true"
                  />
                </span>
              </label>
            </template>
            <template #empty>
              <p class="agent-config-empty" role="status">
                {{
                  busy
                    ? "正在读取来源配置…"
                    : agentProviderId
                      ? "当前来源不可用，请重新选择已启用并配置凭据的来源。"
                      : "选择服务商或官方账号后，可配置该 Agent 的模型规则。"
                }}
              </p>
            </template>
          </ServiceAgentModelFields>
        </div>
        <footer class="agent-config-footer">
          <p class="agent-config-hint">
            <Info :size="16" />
            {{
              agentProviderId
                ? "保存后，配置将直接应用到当前 Agent。"
                : "保存后，将停止接管并恢复原有配置。"
            }}
          </p>
          <div class="agent-config-actions">
            <button
              class="btn"
              type="button"
              :disabled="busy"
              @click="closeAgentConfig"
            >
              取消
            </button>
            <button
              class="btn btn-primary"
              type="submit"
              :disabled="busy || Boolean(agentProviderId && !form)"
              :aria-busy="busy"
            >
              保存并应用
            </button>
          </div>
        </footer>
      </form>
    </BaseModal>

    <BaseModal
      v-if="antigravityClient && !officialLogin"
      class="agent-config-modal antigravity-config-modal"
      :title="`配置 ${antigravityClient.label}`"
      description="仅支持通过 Google 授权登录的官方账号。"
      role="dialog"
      aria-modal="true"
      :aria-label="`配置 ${antigravityClient.label}`"
      @close="!busy && (antigravityClientId = '')"
    >
      <form class="agent-config-form" @submit.prevent="runAntigravity(true)">
        <div class="agent-config-body" :aria-busy="busy">
          <label
            v-if="antigravityClient.supportsAccountSwitch"
            class="agent-source-field"
          >
            Google 官方账号
            <span class="agent-select">
              <select
                v-model="antigravityProviderId"
                class="input"
                :disabled="busy"
              >
                <option value="">
                  {{
                    antigravityAccounts.length ? "请选择账号" : "暂无可用账号"
                  }}
                </option>
                <option
                  v-for="account in antigravityAccounts"
                  :key="account.id"
                  :value="account.id"
                >
                  {{ providerDisplayName(account) }}
                </option>
              </select>
              <ChevronDown
                class="agent-select-arrow"
                :size="16"
                aria-hidden="true"
              />
            </span>
          </label>
          <p v-else class="agent-config-empty" role="status">
            请打开客户端，在客户端内完成 Google 登录。
          </p>
        </div>
        <footer class="agent-config-footer">
          <p
            v-if="antigravityClient.supportsAccountSwitch"
            class="agent-config-hint"
          >
            <Info :size="16" />
            应用前请退出 Antigravity。应用后会更新此设备的共享 Google 登录凭据。
          </p>
          <div class="agent-config-actions">
            <button
              v-if="antigravityClient.supportsAccountSwitch"
              class="btn"
              type="button"
              :disabled="busy"
              @click="openOfficialLogin({ kind: 'google_account' })"
            >
              <Plus :size="16" />
              添加账号
            </button>
            <button
              class="btn"
              type="button"
              :disabled="busy"
              @click="runAntigravity(false)"
            >
              打开客户端
            </button>
            <button
              v-if="antigravityClient.supportsAccountSwitch"
              class="btn btn-primary"
              type="submit"
              :disabled="busy || !selectedAntigravityAccount"
            >
              应用并打开
            </button>
          </div>
        </footer>
      </form>
    </BaseModal>

    <BaseModal
      v-if="wbClient && !officialLogin"
      class="agent-config-modal wb-client-config-modal"
      :title="`配置 ${wbClient.label}`"
      description="通过替换客户端官方登录态文件切换当前账号。"
      role="dialog"
      aria-modal="true"
      :aria-label="`配置 ${wbClient.label}`"
      @close="!busy && (wbClientId = '')"
    >
      <form
        class="agent-config-form"
        @submit.prevent="runWorkBuddySwitch(true)"
      >
        <div class="agent-config-body wb-switch-body" :aria-busy="busy">
          <div class="wb-client-meta">
            <div class="wb-client-meta-head">
              <div class="wb-client-status-group">
                <span
                  class="wb-status-pill"
                  :class="wbClient.running ? 'is-running' : 'is-idle'"
                >
                  <span class="wb-status-dot" aria-hidden="true"></span>
                  {{ wbClient.running ? "运行中" : "未运行" }}
                </span>
                <span class="wb-client-identity" data-emphasis>
                  {{ wbClientCurrentIdentityLabel(wbClient) }}
                </span>
              </div>
              <span
                class="wb-format-badge"
                :class="{
                  'is-ready':
                    wbClient.activeAuthEncrypted &&
                    wbClient.officialCryptoReady,
                  'is-encrypted':
                    wbClient.activeAuthEncrypted &&
                    !wbClient.officialCryptoReady
                }"
                :title="
                  wbClient.activeAuthEncrypted
                    ? wbClient.officialCryptoReady
                      ? `官方 wb-encrypted 格式（keyId: ${wbClient.activeAuthKeyId || '已匹配'}），支持原格式解密与重加密`
                      : wbClient.officialCryptoError ||
                        `加密格式：${wbClient.activeAuthEncryptionKind || 'encrypted'}`
                    : '明文 session JSON'
                "
              >
                {{
                  wbClient.activeAuthEncrypted
                    ? wbClient.officialCryptoReady
                      ? "官方加密 · 就绪"
                      : "加密格式"
                    : "明文 JSON"
                }}
              </span>
            </div>

            <div class="wb-client-meta-path">
              <span class="wb-client-meta-label">登录文件</span>
              <code class="wb-client-path" :title="wbClient.activeAuthPath">{{
                wbClient.activeAuthPath
              }}</code>
            </div>
          </div>

          <label class="agent-source-field wb-switch-field">
            <span class="wb-switch-label">目标账号</span>
            <span class="agent-select">
              <select
                v-model="wbSwitchAccountId"
                class="input"
                :disabled="busy"
              >
                <option value="">
                  {{
                    wbSwitchCandidates.length ? "请选择账号" : "暂无可用账号"
                  }}
                </option>
                <option
                  v-for="acc in wbSwitchCandidates"
                  :key="acc.id"
                  :value="acc.id"
                  :disabled="acc.status === 'WORKBUDDY_REAUTH_REQUIRED'"
                >
                  {{ wbAccountDisplayName(acc)
                  }}{{
                    acc.status === "WORKBUDDY_REAUTH_REQUIRED"
                      ? "（需重新授权）"
                      : wbClient.matchedAccountId === acc.id
                        ? "（当前登录）"
                        : ""
                  }}
                </option>
              </select>
              <ChevronDown
                class="agent-select-arrow"
                :size="16"
                aria-hidden="true"
              />
            </span>
          </label>

          <div class="wb-switch-options">
            <label class="wb-switch-option">
              <input
                v-model="wbSwitchShareSessions"
                type="checkbox"
                :disabled="busy"
              />
              <span class="wb-switch-option-copy">
                <strong class="wb-switch-option-title"
                  >迁移本地聊天记录与置顶会话</strong
                >
                <span class="wb-switch-option-desc"
                  >按 UID 精确更新
                  <code>workbuddy.db</code>，自动备份且失败可回滚</span
                >
              </span>
            </label>

            <label
              v-if="
                wbClient.activeAuthEncrypted && !wbClient.officialCryptoReady
              "
              class="wb-switch-option is-warning"
            >
              <input
                v-model="wbSwitchAllowPlaintext"
                type="checkbox"
                :disabled="busy"
              />
              <span class="wb-switch-option-copy">
                <strong class="wb-switch-option-title"
                  >备份原加密文件，并以明文 JSON 覆盖写入</strong
                >
                <span class="wb-switch-option-desc">
                  {{
                    wbClient.officialCryptoError ||
                    `当前文件采用 ${wbClient.activeAuthEncryptionKind || "encrypted"} 加密，暂无法使用官方密钥重加密`
                  }}；勾选后作为恢复手段覆盖，失败自动回滚
                </span>
              </span>
            </label>
          </div>
        </div>

        <footer class="agent-config-footer wb-switch-footer">
          <p class="agent-config-hint">
            <Info :size="15" />
            <span>仅重启桌面主进程并校验登录态</span>
          </p>
          <div class="agent-config-actions">
            <button
              class="btn"
              type="button"
              :disabled="busy"
              @click="
                openOfficialLogin({
                  kind: 'workbuddy_account',
                  domain: wbClient.domain
                })
              "
            >
              <Plus :size="15" />
              <span>添加账号</span>
            </button>
            <button
              class="btn"
              type="button"
              :disabled="busy || !wbClient.clientFound"
              @click="runWorkBuddyOpenClient"
            >
              <span>打开客户端</span>
            </button>
            <button
              class="btn btn-primary"
              type="submit"
              :disabled="
                busy ||
                !wbSwitchAccountId ||
                (wbClient.activeAuthEncrypted &&
                  !wbClient.officialCryptoReady &&
                  !wbSwitchAllowPlaintext)
              "
            >
              <span>应用并打开</span>
            </button>
          </div>
        </footer>
      </form>
    </BaseModal>

    <BaseModal
      v-if="compatibilityForm"
      title="Agent 兼容性测试"
      :description="`${providerName(compatibilityForm.providerId)} · 验证工具调用、工具结果与流式文本兼容性。`"
      @close="closeCompatibilityTest"
    >
      <div class="provider-form">
        <label class="form-field"
          >Agent<select
            v-model="compatibilityForm.agentType"
            class="input"
            @change="updateTestAgent"
          >
            <option
              v-for="agent in testAgents"
              :key="agent.id"
              :value="agent.id"
            >
              {{ agent.label }}
            </option>
          </select></label
        >
        <label class="form-field"
          >模型<select v-model="compatibilityForm.modelId" class="input">
            <option
              v-for="model in providerModels(
                compatibilityForm.providerId
              ).filter((item) => item.enabled)"
              :key="model.id"
              :value="model.id"
            >
              {{ model.displayName }} · {{ model.upstreamModelId }}
            </option>
          </select></label
        >
        <div class="card-actions">
          <button class="btn" :disabled="busy" @click="closeCompatibilityTest">
            返回管理
          </button>
          <button
            class="btn btn-primary"
            :disabled="busy || !compatibilityForm.modelId"
            @click="
              perform('test', {
                ...compatibilityForm,
                agentVersion: agentVersion(compatibilityForm.agentType)
              })
            "
          >
            测试工具与流式兼容
          </button>
        </div>
      </div>
    </BaseModal>

    <BaseModal
      v-if="deleteProvider"
      width="440px"
      title="删除服务商"
      @close="deleteProvider = null"
    >
      <template #header>
        <div class="delete-modal-header">
          <span class="delete-modal-icon" aria-hidden="true">
            <Trash2 :size="18" />
          </span>
          <div class="delete-modal-title-group">
            <h2>删除服务商</h2>
            <p>确认后将移除此服务商配置</p>
          </div>
        </div>
        <button
          class="delete-modal-close"
          type="button"
          aria-label="关闭"
          @click="deleteProvider = null"
        >
          ×
        </button>
      </template>
      <div class="delete-modal-body">
        <div class="delete-target-card">
          <span class="delete-target-avatar">
            <AiIcon
              v-if="deleteProvider.icon"
              :name="deleteProvider.icon"
              :alt="deleteProvider.name"
            />
            <Server v-else :size="18" />
          </span>
          <div class="delete-target-info">
            <strong class="delete-target-name">{{
              deleteProvider.name
            }}</strong>
            <span class="delete-target-meta">{{
              deleteProvider.baseUrl ||
              (deleteProvider.kind === "codex_account"
                ? "Codex 官方账号"
                : deleteProvider.kind === "google_account"
                  ? "Google 官方账号"
                  : "未填写基础地址")
            }}</span>
          </div>
        </div>
        <ul class="delete-modal-notes">
          <li>删除后将无法继续在各 Agent 中使用该服务商。</li>
          <li>历史用量统计记录会继续保留。</li>
          <li>若仍有 Agent 正在使用，请先停止接管。</li>
        </ul>
        <div class="delete-modal-footer">
          <button
            class="btn"
            type="button"
            :disabled="busy"
            @click="deleteProvider = null"
          >
            取消
          </button>
          <button
            class="btn btn-danger"
            type="button"
            :disabled="busy"
            @click="removeProvider"
          >
            确认删除
          </button>
        </div>
      </div>
    </BaseModal>
    <BaseModal
      v-if="backup"
      title="文件恢复对照"
      description="内容可能包含本地网关 Token，请妥善保管。手动恢复原始内容后可重试解除接管。"
      @close="backup = null"
    >
      <div class="provider-form">
        <p>{{ backup.path }}</p>
        <label class="form-field"
          >接管前（{{
            backup.beforeExists ? "原文件存在" : "原文件不存在，应删除接管文件"
          }}）<textarea
            class="input code-input"
            :value="backup.before"
            rows="10"
            readonly
          ></textarea></label
        ><label class="form-field"
          >本程序写入内容<textarea
            class="input code-input"
            :value="backup.after"
            rows="10"
            readonly
          ></textarea>
        </label>
      </div>
    </BaseModal>
  </section>
</template>

<script setup>
import ThemeSlot from "@/components/ThemeSlot.vue"
import { computed, onMounted, onUnmounted, ref, watch } from "vue"

import {
  Ban,
  Bot,
  Check,
  ChevronDown,
  ChevronRight,
  Eye,
  EyeOff,
  Info,
  KeyRound,
  LogIn,
  Plus,
  Power,
  RefreshCw,
  Search,
  Server,
  Settings2,
  ShieldCheck,
  SquarePen,
  Trash2
} from "lucide-vue-next"
import AiIcon from "@/components/AiIcon.vue"
import BaseModal from "@/components/BaseModal.vue"
import ProviderIconPicker from "./ProviderIconPicker.vue"
import ProviderModelListEditor from "./ProviderModelListEditor.vue"
import CodexAccountLoginModal from "./CodexAccountLoginModal.vue"
import GoogleAccountModal from "./GoogleAccountModal.vue"
import AntigravityRecoveryDialog from "./AntigravityRecoveryDialog.vue"
import { useAntigravityRecovery } from "../composables/useAntigravityRecovery"
import ServiceAgentModelFields from "./ServiceAgentModelFields.vue"
import ServiceGatewayManager from "./ServiceGatewayManager.vue"
import ServiceOfficialAccountOverview from "./ServiceOfficialAccountOverview.vue"
import ServiceOfficialAccountDetail from "./ServiceOfficialAccountDetail.vue"
import ServiceProviderOverview from "./ServiceProviderOverview.vue"
import WorkBuddyOfficialCard from "@/features/workbuddy/components/WorkBuddyOfficialCard.vue"
import WorkBuddyProviderDialogs from "@/features/workbuddy/components/WorkBuddyProviderDialogs.vue"
import { serviceProviderApi } from "@/api/modules/service-providers"
import { workbuddyApi } from "@/api/modules/workbuddy"
import {
  formatCredits,
  parseWorkBuddyQuota
} from "@/features/workbuddy/utils/quotaParser"
import { ElMessageBox } from "element-plus"
import "element-plus/es/components/message-box/style/css"
import { createMessage } from "@/utils/message"
import {
  formatDateTime,
  formatGoogleQuotaGroups,
  formatServiceProviderName
} from "@/utils/formatters"

const props = defineProps({
  initialState: { type: Object, default: () => ({}) },
  cliTargets: { type: Array, default: () => [] },
  runtimeConfigSchemas: { type: Object, default: () => ({}) },
  loginState: { type: Object, default: null }
})
const data = ref({
  providers: [],
  models: [],
  bindings: [],
  keys: [],
  instances: [],
  managedFiles: [],
  ...props.initialState
})
const busy = ref(false)
const providerTab = ref("agents")
const openQuickSwitchAgentId = ref("")
const quickSwitchSearch = ref("")
const openApplyProviderId = ref("")
const switchingAgents = ref({})
const ANTIGRAVITY_STORAGE_KEY = "ai-manager:antigravity-last-accounts"
function loadAntigravityLastAccounts() {
  try {
    return (
      JSON.parse(localStorage.getItem(ANTIGRAVITY_STORAGE_KEY) || "{}") || {}
    )
  } catch {
    return {}
  }
}
const antigravityLastAccounts = ref(loadAntigravityLastAccounts())
function saveAntigravityLastAccount(clientId, providerId) {
  const next = { ...antigravityLastAccounts.value, [clientId]: providerId }
  antigravityLastAccounts.value = next
  try {
    localStorage.setItem(ANTIGRAVITY_STORAGE_KEY, JSON.stringify(next))
  } catch {
    // 忽略本地存储不可用异常
  }
}
const showCreateOptions = ref(false)
const officialLogin = ref(null)
const officialLoginState = ref(null)
const refreshingQuotaIds = ref(new Set())
const officialQuotaErrors = ref({})
const countdownNow = ref(Date.now())
let countdownTimer
let officialLoginRequest = 0
let officialQuotaTask
let disposed = false
const createSources = [
  {
    kind: "api",
    label: "API 服务商",
    icon: "codex.svg",
    hint: "配置 OpenAI 兼容地址与 API Key"
  },
  {
    kind: "codex_account",
    label: "GPT / Codex 官方账号",
    icon: "codex.svg",
    hint: "官方登录，也支持导入 auth.json"
  },
  {
    kind: "google_account",
    label: "Google 账号",
    icon: "google.svg",
    hint: "Google 授权登录，使用官方模型与额度"
  },
  {
    kind: "workbuddy_account",
    label: "WorkBuddy 官方账号",
    icon: "codebuddy.svg",
    hint: "国内版 / 国际版授权登录、本机导入、额度与自动签到"
  }
]
const wbAccounts = ref([])
const wbBusyId = ref("")
const wbRefreshingIds = ref(new Set())
const wbQuotaAccount = ref(null)
const wbCheckinAccount = ref(null)
const wbTagsAccount = ref(null)
const wbClientId = ref("")
const wbSwitchAccountId = ref("")
const wbSwitchShareSessions = ref(false)
const wbSwitchAllowPlaintext = ref(false)
let wbUnlisten = null
const wbGatewayProviderByAccountId = computed(() => {
  const map = new Map()
  for (const wb of data.value.workbuddyAccounts || []) {
    const provider = data.value.providers.find((p) => p.id === wb.providerId)
    if (provider && wb.accountId) map.set(wb.accountId, provider)
  }
  return map
})
const wbGatewayProviderForAccount = (accountId) =>
  wbGatewayProviderByAccountId.value.get(accountId) || null
const showDisabledItems = ref(false)
const showGatewayManager = ref(false)
const managerProviderId = ref("")
const gatewayTab = ref("agents")
const detailProviderId = ref("")
const detailTab = ref("overview")
const providerTabs = [
  { id: "agents", label: "Agent 列表", icon: Bot },
  { id: "api", label: "服务商", icon: Server },
  { id: "codex_account", label: "官方账号", icon: ShieldCheck }
]
// Agent 管理使用来源，服务商与官方账号各自维护连接和凭据。
// WorkBuddy 账号已自动同步到共享网关，但在官方账号页统一由 WorkBuddyOfficialCard 展示，避免重复卡片。
const scopedProviders = computed(() =>
  data.value.providers.filter((item) =>
    providerTab.value === "api"
      ? item.kind === "api"
      : item.kind !== "api" && item.kind !== "workbuddy_acp"
  )
)
const disabledProviderCount = computed(
  () => scopedProviders.value.filter((item) => !item.enabled).length
)
const visibleProviders = computed(() =>
  scopedProviders.value.filter(
    (item) => showDisabledItems.value || item.enabled
  )
)
const detailProvider = computed(() =>
  data.value.providers.find((item) => item.id === detailProviderId.value)
)
// 详情页沿用当前服务商的公开凭据与实际接管实例，切换标签不额外请求。
const detailKeys = computed(() =>
  data.value.keys.filter((item) => item.providerId === detailProviderId.value)
)
const detailInstances = computed(() =>
  providerInstances(detailProviderId.value)
)
const keyStatusLabels = {
  active: "可用",
  archived: "已归档",
  unreadable: "无法读取",
  revoked: "已撤销"
}
const syncStatusLabels = {
  pending: "待同步",
  synced: "已同步",
  conflict: "配置冲突",
  restored: "已恢复"
}
const clientProtocolLabels = {
  responses: "Responses",
  messages: "Messages",
  chat: "Chat Completions",
  all: "多协议"
}
const agentIcons = {
  codex: "codex.svg",
  claude: "claudecode.svg",
  "claude-desktop": "claude.svg"
}
const detailTabs = computed(() => [
  { id: "overview", label: "基本信息" },
  ...(detailProvider.value?.kind === "api"
    ? [{ id: "keys", label: "API Key" }]
    : [{ id: "account", label: "完整信息" }]),
  { id: "instances", label: "关联 Agent" }
])
const officialAccountDetail = ref(null)
const officialAccountDetailLoading = ref(false)
const officialAccountDetailError = ref("")
let officialAccountDetailRequest = 0
let officialAccountDetailLoadingFor = ""

async function loadOfficialAccountDetail(providerId, force = false) {
  if (!providerId) return
  if (
    officialAccountDetailLoading.value &&
    officialAccountDetailLoadingFor === providerId
  ) {
    return
  }
  if (
    !force &&
    officialAccountDetail.value?.id === providerId &&
    !officialAccountDetailError.value
  ) {
    return
  }
  const requestId = ++officialAccountDetailRequest
  officialAccountDetailLoadingFor = providerId
  officialAccountDetailLoading.value = true
  officialAccountDetailError.value = ""
  try {
    const result = await serviceProviderApi.invoke("account-detail", {
      id: providerId
    })
    if (requestId !== officialAccountDetailRequest) return
    officialAccountDetail.value = result
  } catch (error) {
    if (requestId !== officialAccountDetailRequest) return
    officialAccountDetailError.value = error?.message || String(error)
  } finally {
    if (requestId === officialAccountDetailRequest) {
      officialAccountDetailLoading.value = false
      officialAccountDetailLoadingFor = ""
    }
  }
}

function clearOfficialAccountDetail() {
  officialAccountDetailRequest += 1
  officialAccountDetailLoadingFor = ""
  officialAccountDetail.value = null
  officialAccountDetailLoading.value = false
  officialAccountDetailError.value = ""
}

watch(detailProviderId, (id) => {
  const keepOnAccountTab =
    Boolean(id) &&
    detailTab.value === "account" &&
    detailProvider.value?.kind !== "api"
  clearOfficialAccountDetail()
  if (keepOnAccountTab) {
    loadOfficialAccountDetail(id)
  }
})

watch(detailTab, (tab) => {
  if (tab !== "account") {
    clearOfficialAccountDetail()
    return
  }
  if (detailProvider.value && detailProvider.value.kind !== "api") {
    loadOfficialAccountDetail(detailProvider.value.id, true)
  }
})
const form = ref(null)
const editorSnapshot = ref("")
const switchingKeyId = ref("")
const fetchingModels = ref(false)
const revealedKeyIds = ref({})
let keyDraftSequence = 0
// 当前编辑表单中生效中的 API Key。
const activeEditorKey = computed(() =>
  form.value?.kind === "api"
    ? form.value.keys.find((key) => key.isActive && key.status === "active") ||
      null
    : null
)
const editorModelCatalogTitle = computed(() => {
  if (!activeEditorKey.value) return "服务商模型目录"
  const label = activeEditorKey.value.name || activeEditorKey.value.logicalId
  return `模型目录 · ${label}`
})
const hasUnsavedEditorChanges = computed(() => {
  if (!form.value?.id || !editorSnapshot.value) return false
  return captureEditorSnapshot(form.value) !== editorSnapshot.value
})
// 模型草稿只允许保存给编辑前的当前 Key。
const editingActiveKey = computed(() => {
  if (!form.value?.id || form.value.kind !== "api") return false
  const current = activeEditorKey.value
  return current
    ? Boolean(changedApiKey(current))
    : form.value.keys.some(changedApiKey)
})
const editorSection = ref("provider")
const agentConfig = ref(null)
const agentProviderId = ref("")
const sourceGroups = computed(() =>
  [
    { kind: "api", label: "服务商" },
    { kind: "codex_account", label: "GPT / Codex 官方账号" },
    { kind: "google_account", label: "Google 账号" },
    { kind: "workbuddy_acp", label: "WorkBuddy ACP" }
  ]
    .map((group) => ({
      ...group,
      providers: data.value.providers.filter(
        (item) => item.enabled && item.kind === group.kind
      )
    }))
    .filter((group) => group.providers.length)
)
const totalSourceCount = computed(() =>
  sourceGroups.value.reduce((sum, group) => sum + group.providers.length, 0)
)
const filteredSourceGroups = computed(() => {
  const keyword = quickSwitchSearch.value.trim().toLowerCase()
  if (!keyword) return sourceGroups.value
  return sourceGroups.value
    .map((group) => ({
      ...group,
      providers: group.providers.filter((provider) => {
        const haystack = [
          providerDisplayName(provider),
          provider.note || "",
          provider.baseUrl || ""
        ]
          .join(" ")
          .toLowerCase()
        return haystack.includes(keyword)
      })
    }))
    .filter((group) => group.providers.length)
})
const detectedAgents = computed(() =>
  props.cliTargets.filter(
    (item) =>
      item.installed && ["codex", "claude", "claude-desktop"].includes(item.id)
  )
)
// 原生登录客户端只在 Agent 列表展示，不参与网关接管和模型配置。
const agentCards = computed(() => {
  const clients = data.value.antigravityClients
  const nativeClients = Array.isArray(clients)
    ? (clients.length
        ? clients
        : [{ id: "antigravity", label: "Antigravity", installed: false }]
      ).map((item) => ({
        ...item,
        nativeLogin: true,
        nativeKind: "antigravity",
        icon: "antigravity.svg"
      }))
    : []
  const wbNativeClients = Array.isArray(data.value.workbuddyClients)
    ? data.value.workbuddyClients
        .filter((item) => item?.loggedIn)
        .map((item) => ({
          ...item,
          nativeLogin: true,
          nativeKind: "workbuddy",
          icon: "codebuddy.svg"
        }))
    : []
  return [...detectedAgents.value, ...nativeClients, ...wbNativeClients]
})
const wbClient = computed(
  () =>
    data.value.workbuddyClients?.find(
      (client) => client.id === wbClientId.value
    ) || null
)
const wbSwitchCandidates = computed(() => {
  if (!wbClient.value) return []
  return wbAccounts.value.filter((acc) => acc.domain === wbClient.value.domain)
})
const wbAccountDisplayName = (acc) => {
  const nick = String(acc?.nickname || "").trim()
  const email = String(acc?.email || "").trim()
  const primary = nick || email || acc?.uid || acc?.id || ""
  // 昵称本身已是邮箱且与脱敏邮箱（如 h****@gmail.com）同时存在时，避免重复展示。
  const emailIsMaskedDup =
    nick.includes("@") && email.includes("@") && email.includes("*")
  const secondary =
    nick && email && nick !== email && !emailIsMaskedDup ? ` · ${email}` : ""
  const ent = acc?.enterpriseName ? ` [${acc.enterpriseName}]` : ""
  return `${primary}${secondary}${ent}`
}
const antigravityClientId = ref("")
const antigravityProviderId = ref("")
const antigravityClient = computed(() =>
  data.value.antigravityClients?.find(
    (client) => client.id === antigravityClientId.value
  )
)
const antigravityAccounts = computed(() =>
  data.value.providers.filter(
    (item) =>
      item.kind === "google_account" &&
      item.enabled &&
      item.hasCredential &&
      Boolean(googleAccount(item.id)?.subject) &&
      googleAccount(item.id)?.metadata?.authProvider === "agy_cli" &&
      googleAccount(item.id)?.metadata?.status !== "reauth_required"
  )
)
const selectedAntigravityAccount = computed(() =>
  antigravityAccounts.value.find(
    (account) => account.id === antigravityProviderId.value
  )
)
const agentBindingIndex = computed(
  () =>
    form.value?.bindings.findIndex(
      (item) => item.agentType === agentConfig.value?.id
    ) ?? -1
)
const agentBinding = computed({
  get: () => form.value?.bindings[agentBindingIndex.value] || null,
  set: (value) => {
    if (form.value && agentBindingIndex.value >= 0)
      form.value.bindings[agentBindingIndex.value] = value
  }
})
// 简单模型列表与高级详情共用一份草稿，避免编辑名称时丢失价格和目录扩展。
const draftModels = computed(() => {
  try {
    return parseDraftModels()
  } catch {
    return []
  }
})
const availableAgentModels = computed(() =>
  draftModels.value.filter(
    (item) =>
      item.enabled &&
      (form.value?.kind !== "codex_account" ||
        item.catalog?.visibility !== "hide")
  )
)
const disabledCatalogModels = computed(() =>
  form.value?.kind === "codex_account"
    ? draftModels.value.filter(
        (model) =>
          model.inOfficialCatalog &&
          !model.enabled &&
          model.catalog?.visibility !== "hide"
      )
    : []
)
const enableableCodexModels = computed(() =>
  agentConfig.value?.id === "codex"
    ? disabledCatalogModels.value.filter((model) => model.codexCatalogEligible)
    : []
)
const unavailableOfficialModels = computed(() =>
  disabledCatalogModels.value.filter(
    (model) => !enableableCodexModels.value.includes(model)
  )
)
const draftModelNames = computed(() =>
  draftModels.value
    .filter((item) => item.enabled)
    .map((item) => item.upstreamModelId)
    .join("\n")
)
const compatibilityForm = ref(null)
const deleteProvider = ref(null)
const backup = ref(null)
const agents = [
  { id: "codex", label: "Codex" },
  { id: "claude", label: "Claude Code" },
  { id: "claude-desktop", label: "Claude Desktop" }
]
const visibleInstances = computed(() =>
  data.value.instances.filter(
    (item) =>
      !item.configPath.startsWith("test:") &&
      !item.configPath.startsWith("internal:") &&
      item.agentType !== "gateway"
  )
)
const testAgents = computed(() =>
  agents.filter(
    (agent) =>
      detectedAgents.value.some((item) => item.id === agent.id) &&
      data.value.bindings.some(
        (binding) =>
          binding.providerId === compatibilityForm.value?.providerId &&
          binding.agentType === agent.id &&
          binding.enabled
      )
  )
)
// 后端事件与页面刷新都使用同一公开状态，凭据不会进入列表。
watch(
  () => props.initialState,
  (value) => {
    if (value?.providers) data.value = value
  },
  { deep: true }
)
// 进入官方账号列表才查询额度，普通状态刷新和 Agent 配置只读已有缓存。
watch(providerTab, (tab) => {
  if (tab === "codex_account") refreshOfficialQuotas()
})
function handleDocumentClick() {
  closePopovers()
}
function handleDocumentKeydown(event) {
  if (event.key === "Escape") closePopovers()
}
onMounted(() => {
  // 倒计时只更新本地展示，不随每次计时请求官方额度。
  countdownTimer = setInterval(() => {
    countdownNow.value = Date.now()
  }, 1000)
  document.addEventListener("click", handleDocumentClick)
  document.addEventListener("keydown", handleDocumentKeydown)
  loadWorkBuddyAccounts()
  wbUnlisten = workbuddyApi.onAccountsChanged(() => {
    loadWorkBuddyAccounts()
  })
})
watch(
  () => props.loginState,
  (value) => {
    if (
      officialLogin.value?.kind !== "codex_account" ||
      !officialLoginState.value
    )
      return
    officialLoginState.value = value
    if (value?.status === "success" && !busy.value) completeOfficialLogin()
  }
)
const agentLabel = (id) =>
  agents.find((item) => item.id === id)?.label || id || "未鉴权"
const agentVersion = (id) =>
  props.cliTargets.find((item) => item.id === id)?.version || ""
const providerName = (id) => {
  const provider = data.value.providers.find((item) => item.id === id)
  return provider ? providerDisplayName(provider) : id
}
const providerAccount = (id) =>
  data.value.accounts?.find((item) => item.providerId === id)
const googleAccount = (id) =>
  data.value.googleAccounts?.find((item) => item.providerId === id)
const workbuddyAccount = (id) =>
  data.value.workbuddyAccounts?.find((item) => item.providerId === id)
function workbuddyQuotaSummary(providerId) {
  const wb = workbuddyAccount(providerId)
  const count = providerModels(providerId).length
  if (!wb || wb.accountExists === false) {
    return `关联 WorkBuddy 账号已移除 · ${count} 个模型`
  }
  const parsed = parseWorkBuddyQuota(wb)
  if (!parsed.hasData) return `WorkBuddy 积分待刷新 · ${count} 个模型`
  if (parsed.unlimited) return `WorkBuddy 积分不限量 · ${count} 个模型`
  const creditText =
    parsed.total !== null
      ? `WorkBuddy 积分 ${formatCredits(parsed.remaining)} / ${formatCredits(parsed.total)}（${parsed.percentRemaining ?? 0}%）`
      : `WorkBuddy 积分剩余 ${formatCredits(parsed.remaining)}`
  return `${creditText} · ${count} 个模型`
}
// Google 使用官方共享额度分组，Codex 保持原来的周期卡片样式。
const officialQuotaGroups = computed(() =>
  Object.fromEntries(
    data.value.providers
      .filter((provider) => provider.kind !== "api")
      .map((provider) => {
        if (provider.kind === "google_account")
          return [
            provider.id,
            formatGoogleQuotaGroups(
              googleAccount(provider.id)?.metadata?.quotaGroups
            )
          ]
        if (provider.kind === "workbuddy_acp") return [provider.id, []]
        const windows = quotaWindows(provider)
        return [provider.id, windows.length ? [{ id: "codex", windows }] : []]
      })
  )
)
// 错误按账号展示；只提取接口的原因，授权失效和网络故障使用不同的操作入口。
const officialAccountIssues = computed(() =>
  Object.fromEntries(
    data.value.providers
      .filter((provider) => provider.kind !== "api")
      .map((provider) => {
        if (provider.kind === "workbuddy_acp") {
          const wb = workbuddyAccount(provider.id)
          if (!wb || wb.accountExists === false) {
            return [
              provider.id,
              {
                message: "关联的 WorkBuddy 账号已删除，请移除或重新绑定。",
                requiresReauth: false
              }
            ]
          }
          if (wb.status === "WORKBUDDY_REAUTH_REQUIRED") {
            return [
              provider.id,
              {
                message: "WorkBuddy 登录态已失效，请重新授权。",
                requiresReauth: true
              }
            ]
          }
          if (officialQuotaErrors.value[provider.id]) {
            return [
              provider.id,
              {
                message: officialQuotaErrors.value[provider.id].message,
                requiresReauth: false
              }
            ]
          }
          return [provider.id, null]
        }
        const account =
          provider.kind === "google_account"
            ? googleAccount(provider.id)
            : providerAccount(provider.id)
        const metadata = account?.metadata || {}
        const failure =
          officialQuotaErrors.value[provider.id] ||
          account?.quota?.refreshError ||
          (["error", "reauth_required"].includes(metadata.status) ||
          metadata.quotaWarning
            ? { message: metadata.message || metadata.quotaWarning }
            : account?.refreshStatus === "failed"
              ? { message: "官方额度刷新失败，请重试。" }
              : null)
        if (!failure) return [provider.id, null]
        const raw = failure.message || "官方额度刷新失败，请重试。"
        let detail
        try {
          if (raw.includes("{"))
            detail = JSON.parse(raw.slice(raw.indexOf("{")))
        } catch {
          // 连接失败等错误没有 JSON 响应，直接使用简短的错误原因。
        }
        const status = Number(
          failure.statusCode ||
            detail?.status ||
            raw.match(/(?:HTTP\s*|请求失败[：:]\s*)(\d{3})/i)?.[1]
        )
        const requiresReauth =
          metadata.status === "reauth_required" ||
          status === 401 ||
          antigravityRecovery.isAntigravityReauthError(
            metadata.errorCode ? `[${metadata.errorCode}]` : ""
          ) ||
          antigravityRecovery.isAntigravityReauthError(raw)
        const reason = requiresReauth
          ? /token_expired|token has expired|凭据已过期/i.test(raw)
            ? "登录凭据已过期，请重新授权。"
            : "登录授权已失效，请重新授权。"
          : detail?.error?.message ||
            detail?.detail?.message ||
            detail?.message ||
            (detail
              ? "官方额度刷新失败，请稍后重试。"
              : raw
                  .replace(/^系统调用失败[：:]\s*/, "")
                  .replace(/^\[AGY_[A-Z_]+\]\s*/, ""))
        return [
          provider.id,
          {
            message: `${reason}${status ? `（HTTP ${status}）` : ""}`,
            requiresReauth
          }
        ]
      })
  )
)
const providerDisplayName = (provider) =>
  formatServiceProviderName(provider, data.value)
const providerModels = (id) =>
  data.value.models.filter((item) => item.providerId === id)
const providerInstances = (id) =>
  visibleInstances.value.filter(
    (item) => item.providerId === id && item.status === "active"
  )
// 启动标识只取客户端真实接管结果，授权和内置会话不代表客户端已启用。
const currentAgentInstance = (agent) =>
  visibleInstances.value.find(
    (item) =>
      item.agentType === agent &&
      item.status === "active" &&
      data.value.providers.some(
        (provider) => provider.id === item.providerId && provider.enabled
      )
  )
const currentAgentProvider = (agent) => {
  const instance = currentAgentInstance(agent)
  if (!instance) return null
  return (
    data.value.providers.find((item) => item.id === instance.providerId) || null
  )
}
const detailAgentInstance = (agentId) =>
  detailInstances.value.find((item) => item.agentType === agentId) || null
const isAgentSwitching = (agentId) => Boolean(switchingAgents.value[agentId])
const antigravityLastAccount = (clientId) => {
  const providerId = antigravityLastAccounts.value[clientId]
  if (!providerId) return null
  return (
    antigravityAccounts.value.find((item) => item.id === providerId) || null
  )
}
const antigravityCurrentSource = (agent) => {
  const account = antigravityLastAccount(agent.id)
  if (account) return `最近应用：${providerDisplayName(account)}`
  return "仅支持 Google 官方账号"
}
const wbClientCurrentIdentityLabel = (client) => {
  if (!client) return "未知状态"
  if (client.matchedAccountLabel) return `已登录：${client.matchedAccountLabel}`
  if (client.activeAuthNickname) return `已登录：${client.activeAuthNickname}`
  if (client.activeAuthEmail) return `已登录：${client.activeAuthEmail}`
  if (client.activeAuthUid) {
    return `已登录 · UID ${client.activeAuthUid.slice(0, 8)}…`
  }
  return "检测到本机登录态"
}
const nativeClientCurrentSource = (agent) => {
  if (agent.nativeKind === "workbuddy") {
    const base = wbClientCurrentIdentityLabel(agent)
    const parts = [base]
    if (agent.running) parts.push("运行中")
    if (agent.activeAuthEncrypted && !agent.officialCryptoReady) {
      parts.push("加密密钥不可用")
    }
    return parts.join(" · ")
  }
  return antigravityCurrentSource(agent)
}
const currentAgentSource = (agent) => {
  const instance = currentAgentInstance(agent)
  if (!instance) return "尚未选择使用来源"
  const provider = data.value.providers.find(
    (item) => item.id === instance.providerId
  )
  const binding = data.value.bindings.find(
    (item) =>
      item.providerId === instance.providerId && item.agentType === agent
  )
  const model = data.value.models.find(
    (item) => item.id === binding?.defaultModelId
  )
  const modelText = model
    ? ` · ${model.displayName || model.upstreamModelId}`
    : ""
  return `${providerDisplayName(provider)}${modelText}${instance.syncStatus === "synced" ? "" : " · 待同步"}`
}
function providerQuotaBadge(provider) {
  if (provider.kind === "api") return null
  if (provider.kind === "workbuddy_acp") {
    const wb = workbuddyAccount(provider.id)
    if (!wb) return null
    const parsed = parseWorkBuddyQuota(wb)
    if (!parsed.hasData) return null
    if (parsed.unlimited) return { label: "不限量", tone: "success" }
    if (parsed.percentRemaining == null) return null
    const tone =
      parsed.percentRemaining < 15
        ? "danger"
        : parsed.percentRemaining < 35
          ? "warning"
          : "success"
    return { label: `余 ${parsed.percentRemaining}%`, tone }
  }
  const groups = officialQuotaGroups.value[provider.id] || []
  const windows = groups
    .flatMap((group) => group.windows || [])
    .filter((item) => item.remaining != null)
  if (!windows.length) return null
  const lowest = windows.reduce((min, item) =>
    item.remaining < min.remaining ? item : min
  )
  const tone =
    lowest.remaining < 10
      ? "danger"
      : lowest.remaining < 30
        ? "warning"
        : "success"
  return { label: `余 ${lowest.remaining}%`, tone }
}
function closePopovers() {
  openQuickSwitchAgentId.value = ""
  openApplyProviderId.value = ""
  quickSwitchSearch.value = ""
}
function toggleQuickSwitch(agentId) {
  openApplyProviderId.value = ""
  if (openQuickSwitchAgentId.value === agentId) {
    openQuickSwitchAgentId.value = ""
    quickSwitchSearch.value = ""
  } else {
    openQuickSwitchAgentId.value = agentId
    quickSwitchSearch.value = ""
  }
}
function toggleApplyMenu(providerId) {
  openQuickSwitchAgentId.value = ""
  openApplyProviderId.value =
    openApplyProviderId.value === providerId ? "" : providerId
}
async function quickSwitchAgent(agent, provider) {
  if (busy.value || isAgentSwitching(agent.id)) return
  closePopovers()
  const currentId = currentAgentInstance(agent.id)?.providerId || ""
  const targetId = provider?.id || ""
  if (targetId && currentId === targetId) return
  switchingAgents.value = { ...switchingAgents.value, [agent.id]: true }
  try {
    const result = await serviceProviderApi.invoke("quick-switch", {
      agentType: agent.id,
      providerId: targetId,
      skipModelRefresh: true,
      autoBind: true
    })
    data.value = await serviceProviderApi.invoke("state")
    if (!targetId) {
      createMessage.success(`${agentLabel(agent.id)} 已停止接管并恢复原有配置`)
    } else {
      const modelSuffix = result?.modelName ? `（${result.modelName}）` : ""
      createMessage.success(
        `${agentLabel(agent.id)} 已切换至 ${providerDisplayName(provider)}${modelSuffix}`
      )
    }
  } catch (error) {
    const message = error?.message || String(error)
    createMessage.error(message)
    const latest = await serviceProviderApi.invoke("state").catch(() => null)
    if (latest) data.value = latest
    if (provider && /没有可用模型|未授权此 Agent/.test(message)) {
      void openAgentConfig(agent, provider.id)
    }
  } finally {
    const next = { ...switchingAgents.value }
    delete next[agent.id]
    switchingAgents.value = next
  }
}
function openAgentConfigFromDetail(agent) {
  const providerId = detailProviderId.value
  detailProviderId.value = ""
  void openAgentConfig(agent, providerId)
}
const providerRunningAgents = (id) => [
  ...new Set(
    visibleInstances.value
      .filter(
        (item) =>
          item.providerId === id &&
          ["codex", "claude", "claude-desktop"].includes(item.agentType) &&
          item.status === "active" &&
          item.syncStatus === "synced" &&
          data.value.providers.some(
            (provider) => provider.id === id && provider.enabled
          )
      )
      .map((item) => item.agentType)
  )
]
const wbActiveAgentIdsForAccount = (accountId) => {
  const provider = wbGatewayProviderForAccount(accountId)
  return provider ? providerRunningAgents(provider.id) : []
}
const wbRunningAgentsForAccount = (accountId) =>
  wbActiveAgentIdsForAccount(accountId).map((id) => ({
    id,
    label: agentLabel(id)
  }))
const formatTime = (value) =>
  value ? new Date(value).toLocaleString("zh-CN", { hour12: false }) : "—"

// 套餐取已有公开账号缓存，列表展示不额外读取凭据。
function providerPlanLabel(provider) {
  const plan =
    provider.kind === "google_account"
      ? googleAccount(provider.id)?.metadata?.plan
      : providerAccount(provider.id)?.quota?.plan_type
  return (
    {
      free: "免费版",
      plus: "Plus",
      pro: "Pro",
      team: "Team",
      business: "Business",
      enterprise: "Enterprise",
      "g1-pro-tier": "Pro",
      "g1-ultra-tier": "Ultra",
      "free-tier": "免费版",
      FREE: "免费版"
    }[plan] ||
    plan ||
    ""
  )
}

function quotaWindows(provider) {
  const limits = providerAccount(provider.id)?.quota?.rate_limit
  return [limits?.primary_window, limits?.secondary_window]
    .filter(Boolean)
    .map((window, index) => ({
      id: index,
      name:
        window.limit_window_seconds === 604800
          ? "周额度"
          : window.limit_window_seconds >= 86400
            ? `${window.limit_window_seconds / 86400} 天额度`
            : window.limit_window_seconds
              ? `${window.limit_window_seconds / 3600} 小时额度`
              : `额度 ${index + 1}`,
      remaining:
        window.used_percent == null
          ? null
          : Math.max(0, Math.min(100, 100 - window.used_percent)),
      resetAt: Number(window.reset_at) * 1000 || null
    }))
}

// 保留真实重置日期供悬浮查看，卡片内只显示剩余时间。
function formatResetCountdown(value) {
  if (!value) return "重置时间未知"
  const remaining = value - countdownNow.value
  if (remaining <= 0) return "待刷新"
  const minutes = Math.floor(remaining / 60000)
  const days = Math.floor(minutes / 1440)
  const hours = Math.floor((minutes % 1440) / 60)
  return `${days ? `${days}d ` : ""}${hours}h ${minutes % 60}m后重置`
}

function openProviderDetail(provider, tab = "overview") {
  detailProviderId.value = provider.id
  detailTab.value = tab
}

function openGatewayManager(provider) {
  gatewayTab.value = "agents"
  managerProviderId.value =
    provider?.id ||
    managerProviderId.value ||
    data.value.providers.find((item) => item.enabled)?.id ||
    ""
  detailProviderId.value = ""
  showGatewayManager.value = true
}

async function toggleProviderEnabled(provider) {
  if (busy.value) return false
  busy.value = true
  let detail
  try {
    detail = await serviceProviderApi.invoke("detail", { id: provider.id })
  } catch (error) {
    createMessage.error(error?.message || String(error))
    return false
  } finally {
    busy.value = false
  }
  // 后端停用时撤销访问并恢复客户端文件，模型规则和凭据继续保留。
  return perform("save", {
    ...provider,
    ...detail,
    enabled: !Boolean(detail.enabled ?? provider.enabled)
  })
}

async function refresh(refreshQuotas = false) {
  const success = await perform(
    providerTab.value === "agents" ? "refresh-agents" : "state",
    undefined,
    false
  )
  await loadWorkBuddyAccounts()
  // 自动查询由官方标签切换触发，通用状态同步只在明确手动刷新时附带查询额度。
  if (success && refreshQuotas === true) await refreshOfficialQuotas()
  return success
}

async function loadWorkBuddyAccounts() {
  try {
    const res = await workbuddyApi.listAccounts()
    wbAccounts.value = res.accounts || []
    if (wbQuotaAccount.value) {
      const updated = wbAccounts.value.find(
        (a) => a.id === wbQuotaAccount.value.id
      )
      if (updated) wbQuotaAccount.value = updated
    }
    if (wbCheckinAccount.value) {
      const updated = wbAccounts.value.find(
        (a) => a.id === wbCheckinAccount.value.id
      )
      if (updated) wbCheckinAccount.value = updated
    }
    // 同步刷新服务商状态，使自动接入共享网关的 WorkBuddy ACP 立即生效。
    if (!disposed) {
      const latest = await serviceProviderApi.invoke("state").catch(() => null)
      if (!disposed && latest) data.value = latest
    }
  } catch (err) {
    createMessage.error(err?.message || String(err))
  }
}

function openWorkBuddyReauth(account) {
  showCreateOptions.value = false
  detailProviderId.value = ""
  form.value = null
  officialLogin.value = {
    kind: "workbuddy_account",
    domain: account.domain || "workbuddy",
    targetAccountId: account.id
  }
}

async function handleWorkBuddyCheckin(account) {
  wbBusyId.value = account.id
  let shouldRefreshQuota = false
  try {
    const res = await workbuddyApi.checkin(account.id)
    if (res.status === "success") {
      createMessage.success(res.message || "签到成功")
      shouldRefreshQuota = true
    } else if (res.status === "already_checked") {
      createMessage.success(res.message || "今日已签到")
    } else if (res.status === "inactive") {
      createMessage.warning(res.message || "活动未开启")
    } else {
      createMessage.error(res.message || "签到失败")
    }
    await loadWorkBuddyAccounts()
  } catch (err) {
    createMessage.error(err?.message || String(err))
  } finally {
    wbBusyId.value = ""
  }
  // 签到成功后静默刷新该账号额度，及时同步总余额与临期资源包。
  if (shouldRefreshQuota) {
    await handleWorkBuddyRefreshQuota(account, false)
  }
}

async function handleWorkBuddyRefreshQuota(account, notify = true) {
  if (wbRefreshingIds.value.has(account.id)) return
  wbRefreshingIds.value.add(account.id)
  try {
    await workbuddyApi.refreshQuota(account.id)
    if (notify) createMessage.success("WorkBuddy 额度已刷新")
    await loadWorkBuddyAccounts()
  } catch (err) {
    if (notify) createMessage.error(err?.message || String(err))
    await loadWorkBuddyAccounts()
  } finally {
    wbRefreshingIds.value.delete(account.id)
  }
}

async function handleWorkBuddyRefreshToken(account) {
  wbBusyId.value = account.id
  try {
    await workbuddyApi.refreshToken(account.id)
    createMessage.success("Token 续期成功")
    await loadWorkBuddyAccounts()
  } catch (err) {
    createMessage.error(err?.message || String(err))
    await loadWorkBuddyAccounts()
  } finally {
    wbBusyId.value = ""
  }
}

async function handleWorkBuddyDelete(account) {
  try {
    await ElMessageBox.confirm(
      `确定删除 WorkBuddy 账号「${account.nickname || account.email || account.id}」？此操作不可恢复。`,
      "删除官方账号",
      { type: "warning", confirmButtonText: "删除", cancelButtonText: "取消" }
    )
    await workbuddyApi.deleteAccount(account.id)
    createMessage.success("账号已删除")
    await loadWorkBuddyAccounts()
  } catch (err) {
    if (err !== "cancel" && err !== "close") {
      createMessage.error(err?.message || String(err))
    }
  }
}

async function refreshWorkBuddyQuotasSilently() {
  if (disposed || !wbAccounts.value.length) return
  const ids = wbAccounts.value.map((a) => a.id)
  for (const id of ids) wbRefreshingIds.value.add(id)
  try {
    await workbuddyApi.refreshAllQuotas()
    await loadWorkBuddyAccounts()
  } catch {
    // 后台静默刷新失败时不弹窗打扰，错误会保存在账号卡片/明细中。
  } finally {
    for (const id of ids) wbRefreshingIds.value.delete(id)
  }
}

async function refreshOfficialQuotas() {
  if (disposed || providerTab.value !== "codex_account") return
  if (officialQuotaTask) return officialQuotaTask
  // 同批次的每个账号独立刷新，额度各自返回后立即更新。
  officialQuotaTask = Promise.all([
    ...data.value.providers
      .filter(
        (item) => item.kind !== "api" && item.enabled && item.hasCredential
      )
      .map((provider) => refreshQuota(provider, false)),
    refreshWorkBuddyQuotasSilently()
  ])
  try {
    await officialQuotaTask
  } finally {
    officialQuotaTask = null
  }
}

async function refreshQuota(provider, notify = true) {
  // 后台自动刷新不弹窗打扰用户；用户手动刷新 Google 账号时支持重新授权后自动恢复。
  if (
    disposed ||
    !provider.enabled ||
    !provider.hasCredential ||
    (!notify && officialAccountIssues.value[provider.id]?.requiresReauth) ||
    refreshingQuotaIds.value.has(provider.id)
  )
    return false
  refreshingQuotaIds.value.add(provider.id)
  try {
    const runRefresh = () =>
      serviceProviderApi.invoke("refresh-quota", {
        providerId: provider.id
      })
    if (notify && provider.kind === "google_account") {
      await antigravityRecovery.withAntigravityRecovery(
        provider.id,
        runRefresh,
        {
          provider: resolveGoogleProviderForModal(provider.id),
          onRecovered: async () => {
            if (!disposed) data.value = await serviceProviderApi.invoke("state")
          }
        }
      )
    } else {
      await runRefresh()
    }
    delete officialQuotaErrors.value[provider.id]
    if (!disposed) data.value = await serviceProviderApi.invoke("state")
    if (!disposed && notify) createMessage.success("官方额度已刷新")
    return true
  } catch (error) {
    if (!disposed) {
      officialQuotaErrors.value[provider.id] = {
        message: error?.message || String(error)
      }
      const latest = await serviceProviderApi.invoke("state").catch(() => null)
      if (!disposed && latest) data.value = latest
    }
    return false
  } finally {
    refreshingQuotaIds.value.delete(provider.id)
  }
}

async function perform(action, payload, notify = true, returnResult = false) {
  if (busy.value) return false
  busy.value = true
  try {
    const result = await serviceProviderApi.invoke(action, payload)
    data.value = await serviceProviderApi.invoke("state")
    if (notify) createMessage.success("操作已完成")
    return returnResult ? result : true
  } catch (error) {
    createMessage.error(error?.message || String(error))
    // 回滚失败也会更新冲突状态，重新读取后给出可处理的文件。
    if (action !== "state") {
      const result = await serviceProviderApi.invoke("state").catch(() => null)
      if (result) data.value = result
    }
    return false
  } finally {
    busy.value = false
  }
}

async function createSource(source) {
  showCreateOptions.value = false
  if (source.kind === "api")
    await editProvider({ kind: "api", icon: source.icon })
  else openOfficialLogin(source)
}

function openOfficialLogin(provider, tab = "oauth") {
  if (busy.value) return
  if (provider.kind === "workbuddy_acp") {
    const wb = workbuddyAccount(provider.id)
    if (wb?.accountId) {
      openWorkBuddyReauth({
        id: wb.accountId,
        domain: wb.domain || "workbuddy"
      })
    } else {
      createMessage.warning(
        "关联的 WorkBuddy 账号已不存在，请在官方账号中重新登录"
      )
    }
    return
  }
  showCreateOptions.value = false
  detailProviderId.value = ""
  form.value = null
  officialLoginState.value = null
  officialLogin.value = {
    kind: provider.kind,
    provider: provider.id ? provider : null,
    tab
  }
}

async function startOfficialLogin(payload) {
  if (busy.value) return
  busy.value = true
  const request = ++officialLoginRequest
  officialLoginState.value = { status: "starting" }
  try {
    const result = await serviceProviderApi.invoke("login", payload)
    if (disposed || request !== officialLoginRequest) {
      await serviceProviderApi.invoke("cancel-login")
      return
    }
    if (
      officialLogin.value &&
      !["success", "failed", "cancelled"].includes(
        officialLoginState.value?.status
      )
    )
      officialLoginState.value = result
  } catch (error) {
    if (request === officialLoginRequest)
      officialLoginState.value = {
        status: "failed",
        message: error?.message || String(error)
      }
  } finally {
    busy.value = false
    if (officialLoginState.value?.status === "success")
      await completeOfficialLogin()
  }
}

async function cancelOfficialLogin() {
  if (busy.value) return false
  officialLoginRequest += 1
  if (await perform("cancel-login", undefined, false)) {
    officialLoginState.value = null
    return true
  }
  return false
}

async function closeOfficialLogin() {
  if (busy.value) return
  if (
    officialLoginState.value?.status === "pending" &&
    !(await cancelOfficialLogin())
  )
    return
  officialLogin.value = null
}

async function completeOfficialLogin(providerId) {
  const loginKind = officialLogin.value?.kind
  const savedProviderId =
    providerId ||
    officialLoginState.value?.providerId ||
    officialLogin.value?.provider?.id ||
    ""
  if (officialLogin.value?.provider?.id)
    delete officialQuotaErrors.value[officialLogin.value.provider.id]
  officialLogin.value = null
  officialLoginState.value = null
  // 从 Antigravity 添加账号后回到原弹窗，授权成功后仍需用户确认应用。
  const fromAntigravity = Boolean(antigravityClientId.value)
  if (fromAntigravity) antigravityProviderId.value = savedProviderId
  const refreshed = await refresh()
  let modelSyncError = ""
  if (loginKind === "codex_account" && savedProviderId) {
    try {
      await serviceProviderApi.invoke("fetch-models", {
        providerId: savedProviderId,
        agentVersion: agentVersion("codex")
      })
      data.value = await serviceProviderApi.invoke("state")
    } catch (error) {
      modelSyncError = error?.message || String(error)
    }
  }
  if (!fromAntigravity && providerTab.value !== "codex_account") {
    providerTab.value = "codex_account"
  } else if (!fromAntigravity && refreshed && savedProviderId) {
    // 已停在当前标签时不会触发切换监听，直接刷新新授权的 Google 账号。
    const provider = data.value.providers.find(
      (item) => item.id === savedProviderId
    )
    if (provider?.kind === "google_account") void refreshQuota(provider, false)
  }
  if (modelSyncError) {
    createMessage.error(`官方账号已保存，但模型目录同步失败：${modelSyncError}`)
  } else {
    createMessage.success("官方账号已保存，名称已根据登录信息自动生成")
  }
}

async function importOfficialAccount(payload) {
  const result = await perform(
    "import-account",
    {
      id: payload.accountId,
      proxy: payload.proxy,
      content: payload.content
    },
    false,
    true
  )
  if (result) await completeOfficialLogin(result.id)
}

onUnmounted(() => {
  disposed = true
  clearInterval(countdownTimer)
  document.removeEventListener("click", handleDocumentClick)
  document.removeEventListener("keydown", handleDocumentKeydown)
  if (wbUnlisten) {
    wbUnlisten()
    wbUnlisten = null
  }
  officialLoginRequest += 1
  if (officialLoginState.value?.status === "pending")
    serviceProviderApi.invoke("cancel-login").catch(() => {})
})

async function editProvider(provider = {}, section = "provider") {
  if (busy.value) return
  if (section === "provider") agentConfig.value = null
  if (section !== "provider" && !provider.enabled) return
  busy.value = true
  try {
    const { apiKeys = [], ...detail } = provider.id
      ? await serviceProviderApi.invoke(
          section === "provider" && provider.kind === "api"
            ? "key-editor-detail"
            : "detail",
          {
            id: provider.id,
            agentType: section === "agent" ? agentConfig.value?.id : undefined
          }
        )
      : {}
    const activeKey =
      apiKeys.find((key) => key.isActive && key.status === "active") ||
      data.value.keys.find(
        (key) =>
          key.providerId === provider.id &&
          key.isActive &&
          key.status === "active"
      )
    form.value = {
      name: "",
      icon: "",
      kind: "api",
      upstreamProtocol: "responses",
      authMode: "bearer",
      baseUrl: "",
      proxy: "",
      note: "",
      enabled: true,
      ...provider,
      ...detail,
      authMode: detail.authMode || provider.authMode || "bearer",
      enabled: Boolean(detail.enabled ?? provider.enabled ?? true),
      // 保留读取时的原值，用于识别是否真的更换密钥。
      keys: apiKeys.map((key) => ({
        ...key,
        originalName: key.name || key.logicalId,
        name: key.name || key.logicalId,
        originalApiKey: key.apiKey
      })),
      keyName: activeKey?.name || "默认 Key",
      modelsJson: JSON.stringify(
        providerModels(provider.id).map(({ effectivePricing, ...item }) => ({
          ...item,
          enabled: Boolean(item.enabled)
        })),
        null,
        2
      ),
      headersJson: JSON.stringify(detail.headers || {}, null, 2),
      routesJson: JSON.stringify(
        data.value.routes
          ?.filter((item) => item.providerId === provider.id)
          .map((item) => ({ ...item, enabled: Boolean(item.enabled) })) || [],
        null,
        2
      ),
      bindings: agents.map((agent) => {
        const binding = data.value.bindings.find(
          (item) =>
            item.providerId === provider.id && item.agentType === agent.id
        )
        const options = JSON.parse(JSON.stringify(binding?.options || {}))
        // 保留各 Agent 独立参数，已有新模式配置沿用此前默认同步目录的行为。
        if (agent.id === "codex") {
          // 当前目录的子 Agent 设置和模型档位独立于其他 Codex 目录。
          if (detail.codexReasoning) {
            delete options.reasoningOverrides
            delete options.defaultSubagentModel
            delete options.defaultSubagentReasoningEffort
            Object.assign(options, detail.codexReasoning)
          }
          if (
            detail.kind === "codex_account" ||
            provider.kind === "codex_account"
          )
            delete options.reasoningOverrides
          options.syncModelList = Boolean(
            options.syncModelList ?? Boolean(provider.id)
          )
          // 旧子列表不再生效，编辑保存统一使用服务商目录。
          delete options.modelList
          options.serviceTierFast = Boolean(options.serviceTierFast)
          options.modelContextWindowEnabled = Boolean(
            options.modelContextWindowEnabled
          )
          options.modelAutoCompactTokenLimit ??= 900000
        }
        if (agent.id === "claude-desktop") options.modelMappings ??= {}
        return {
          agentType: agent.id,
          enabled: Boolean(binding?.enabled),
          defaultModelName:
            providerModels(provider.id).find(
              (item) => item.id === binding?.defaultModelId
            )?.upstreamModelId || "",
          options
        }
      })
    }
    // 两个弹框复用草稿加载，各自展示和保存对应配置。
    revealedKeyIds.value = {}
    switchingKeyId.value = ""
    editorSnapshot.value = captureEditorSnapshot(form.value)
    editorSection.value = section
    detailProviderId.value = ""
    showGatewayManager.value = false
  } catch (error) {
    createMessage.error(error?.message || String(error))
  } finally {
    busy.value = false
  }
}

function captureEditorSnapshot(editor) {
  if (!editor) return ""
  return JSON.stringify({
    name: editor.name || "",
    icon: editor.icon || "",
    upstreamProtocol: editor.upstreamProtocol || "responses",
    authMode: editor.authMode || "bearer",
    baseUrl: editor.baseUrl || "",
    proxy: editor.proxy || "",
    note: editor.note || "",
    enabled: Boolean(editor.enabled),
    modelsJson: editor.modelsJson || "[]",
    headersJson: editor.headersJson || "{}",
    routesJson: editor.routesJson || "[]",
    keys: (editor.keys || []).map((key) => ({
      id: key.id || "",
      logicalId: key.logicalId || "",
      name: key.name || "",
      apiKey: key.apiKey || ""
    }))
  })
}

function editorKeyModelCount(keyId) {
  const matched = data.value.keys.find((item) => item.id === keyId)
  return matched ? matched.modelCount : null
}

function isKeySecretVisible(key) {
  // 新添加尚未保存的 Key 默认明文，方便粘贴核对；已保存 Key 默认遮罩。
  const entryId = key.id || key.draftId
  if (entryId in revealedKeyIds.value) {
    return Boolean(revealedKeyIds.value[entryId])
  }
  return !key.id
}

function toggleKeyVisibility(key) {
  const entryId = key.id || key.draftId
  revealedKeyIds.value = {
    ...revealedKeyIds.value,
    [entryId]: !isKeySecretVisible(key)
  }
}

async function switchEditorActiveKey(key) {
  if (
    busy.value ||
    switchingKeyId.value ||
    !form.value?.id ||
    !key?.id ||
    key.isActive ||
    key.status !== "active"
  ) {
    return
  }
  // 切换生效 Key 会刷新模型目录，先阻止覆盖未保存的表单草稿。
  if (hasUnsavedEditorChanges.value) {
    createMessage.warning("请先保存当前修改，再切换使用的 API Key")
    return
  }
  const editor = form.value
  switchingKeyId.value = key.id
  busy.value = true
  try {
    const nextState = await serviceProviderApi.invoke("key-select", {
      id: key.id,
      providerId: editor.id
    })
    data.value = nextState
    const detail = await serviceProviderApi.invoke("key-editor-detail", {
      id: editor.id
    })
    const { apiKeys = [] } = detail
    form.value = {
      ...editor,
      revision: detail.revision,
      keys: apiKeys.map((item) => ({
        ...item,
        originalName: item.name || item.logicalId,
        name: item.name || item.logicalId,
        originalApiKey: item.apiKey
      })),
      modelsJson: JSON.stringify(
        providerModels(editor.id).map(({ effectivePricing, ...item }) => ({
          ...item,
          enabled: Boolean(item.enabled)
        })),
        null,
        2
      )
    }
    editorSnapshot.value = captureEditorSnapshot(form.value)
    createMessage.success(
      `已切换至 ${key.name || key.logicalId}，已加载对应模型目录`
    )
  } catch (error) {
    createMessage.error(error?.message || String(error))
  } finally {
    switchingKeyId.value = ""
    busy.value = false
  }
}

function addProviderKey() {
  const keys = form.value.keys
  // 自动标识避开已保存和本次新增的 Key。
  let number = keys.length + 1
  let logicalId = number === 1 ? "default" : `key-${number}`
  while (keys.some((key) => key.logicalId === logicalId)) {
    number += 1
    logicalId = `key-${number}`
  }
  keys.push({
    draftId: ++keyDraftSequence,
    logicalId,
    name: number === 1 ? "默认 Key" : `Key ${number}`,
    apiKey: ""
  })
}

async function openAgentConfig(agent, preselectProviderId = undefined) {
  if (busy.value || !agent.installed) return
  closePopovers()
  agentConfig.value = agent
  agentProviderId.value =
    preselectProviderId !== undefined
      ? preselectProviderId
      : currentAgentInstance(agent.id)?.providerId || ""
  await selectAgentProvider()
}

function openNativeClientConfig(agent) {
  if (agent?.nativeKind === "workbuddy") {
    openWorkBuddyConfig(agent)
    return
  }
  openAntigravityConfig(agent)
}

function openWorkBuddyConfig(agent) {
  if (busy.value || !agent?.installed) return
  wbClientId.value = agent.id
  wbSwitchShareSessions.value = false
  wbSwitchAllowPlaintext.value = false
  const candidates = wbAccounts.value.filter(
    (acc) => acc.domain === agent.domain
  )
  const preferred =
    (agent.matchedAccountId &&
      candidates.find((a) => a.id === agent.matchedAccountId)?.id) ||
    (agent.recordedAccountId &&
      candidates.find((a) => a.id === agent.recordedAccountId)?.id) ||
    candidates.find((a) => a.status !== "WORKBUDDY_REAUTH_REQUIRED")?.id ||
    ""
  wbSwitchAccountId.value = preferred
}

async function runWorkBuddyOpenClient() {
  if (busy.value || !wbClient.value) return
  busy.value = true
  try {
    const result = await workbuddyApi.openClient(wbClient.value.domain)
    wbClientId.value = ""
    createMessage.success(result?.message || "已启动 WorkBuddy 客户端")
  } catch (error) {
    createMessage.error(String(error?.message || error || ""))
  } finally {
    busy.value = false
  }
}

async function runWorkBuddySwitch(launch = true) {
  if (busy.value || !wbClient.value || !wbSwitchAccountId.value) return
  if (
    wbClient.value.activeAuthEncrypted &&
    !wbClient.value.officialCryptoReady &&
    !wbSwitchAllowPlaintext.value
  ) {
    createMessage.warning(
      wbClient.value.officialCryptoError ||
        "官方加密密钥不可用，请先修复客户端路径或勾选明文恢复选项"
    )
    return
  }
  busy.value = true
  try {
    const result = await workbuddyApi.switchAccount({
      domain: wbClient.value.domain,
      accountId: wbSwitchAccountId.value,
      shareSessions: wbSwitchShareSessions.value,
      launch,
      allowPlaintextFallback: wbSwitchAllowPlaintext.value
    })
    wbClientId.value = ""
    await loadWorkBuddyAccounts()
    createMessage.success(result?.message || "WorkBuddy 账号已切换")
  } catch (error) {
    createMessage.error(String(error?.message || error || ""))
  } finally {
    busy.value = false
  }
}

function openAntigravityConfig(agent) {
  if (busy.value || !agent.installed) return
  antigravityClientId.value = agent.id
  const lastAccount = antigravityLastAccount(agent.id)
  antigravityProviderId.value =
    lastAccount?.id ||
    (antigravityAccounts.value.length === 1
      ? antigravityAccounts.value[0].id
      : "")
}

const antigravityRecovery = useAntigravityRecovery()

function resolveGoogleProviderForModal(providerId) {
  const provider = data.value.providers.find((item) => item.id === providerId)
  if (!provider) return null
  const account = googleAccount(providerId)
  return {
    ...provider,
    google: {
      ...(account?.metadata || {}),
      email: account?.email || account?.metadata?.email || ""
    }
  }
}

// 凭据写入与启动结果由原生客户端操作直接返回；授权失效时支持重新授权后自动继续。
async function runAntigravity(apply) {
  if (busy.value || !antigravityClient.value) return
  if (apply && !selectedAntigravityAccount.value) return
  busy.value = true
  try {
    const invokeAction = () =>
      serviceProviderApi.invoke(
        apply ? "antigravity-apply" : "antigravity-open",
        {
          clientId: antigravityClientId.value,
          providerId: antigravityProviderId.value
        }
      )
    const result =
      apply && antigravityProviderId.value
        ? await antigravityRecovery.withAntigravityRecovery(
            antigravityProviderId.value,
            invokeAction,
            {
              provider: resolveGoogleProviderForModal(
                antigravityProviderId.value
              ),
              onRecovered: async () => {
                if (!disposed) {
                  data.value = await serviceProviderApi.invoke("state")
                }
              }
            }
          )
        : await invokeAction()
    if (apply && antigravityProviderId.value) {
      saveAntigravityLastAccount(
        antigravityClientId.value,
        antigravityProviderId.value
      )
    }
    antigravityClientId.value = ""
    createMessage.success(result.message)
  } catch (error) {
    createMessage.error(
      String(error?.message || error || "").replace(/^\[AGY_[A-Z_]+\]\s*/, "")
    )
  } finally {
    busy.value = false
  }
}

async function selectAgentProvider(refreshCatalog = true) {
  form.value = null
  if (!agentProviderId.value) return
  const provider = data.value.providers.find(
    (item) => item.id === agentProviderId.value
  )
  if (!provider?.enabled || !provider.hasCredential) return
  // 打开 Codex 官方账号时同步后台合并的模型目录。
  // 自定义 API 服务商仍只在目录为空时首次获取；保存并应用时会按原流程刷新。
  const shouldRefreshCatalog =
    provider.kind === "codex_account" || !providerModels(provider.id).length
  if (refreshCatalog && shouldRefreshCatalog) {
    const refreshed = await perform(
      "fetch-models",
      {
        providerId: provider.id,
        agentVersion: agentVersion("codex")
      },
      false
    )
    if (
      !refreshed &&
      (provider.kind === "codex_account" || !providerModels(provider.id).length)
    )
      return
  }
  await editProvider(provider, "agent")
  if (form.value) {
    const binding = form.value.bindings[agentBindingIndex.value]
    binding.enabled = true
    const usable = availableAgentModels.value
    if (
      !usable.some((item) => item.upstreamModelId === binding.defaultModelName)
    )
      binding.defaultModelName = usable[0]?.upstreamModelId || ""
    if (
      provider.kind === "codex_account" &&
      !usable.some(
        (item) => item.upstreamModelId === binding.options.defaultSubagentModel
      )
    ) {
      delete binding.options.defaultSubagentModel
      delete binding.options.defaultSubagentReasoningEffort
    }
  }
}

function closeAgentConfig() {
  if (busy.value) return
  agentConfig.value = null
  agentProviderId.value = ""
  form.value = null
}

async function saveAgentConfig() {
  const binding = form.value?.bindings[agentBindingIndex.value]
  const enableCatalogModel = enableableCodexModels.value.some(
    (model) => model.upstreamModelId === binding?.defaultModelName
  )
  if (
    agentProviderId.value &&
    !enableCatalogModel &&
    !availableAgentModels.value.some(
      (model) => model.upstreamModelId === binding?.defaultModelName
    )
  )
    return createMessage.error("请先选择可用模型")
  const targetAgentId = agentConfig.value.id
  const targetProvider = data.value.providers.find(
    (item) => item.id === agentProviderId.value
  )
  if (
    await perform(
      "configure-agent",
      {
        agentType: targetAgentId,
        providerId: agentProviderId.value,
        revision: form.value?.revision,
        defaultModelName: binding?.defaultModelName,
        ...(enableCatalogModel ? { enableCatalogModel: true } : {}),
        options: binding ? JSON.parse(JSON.stringify(binding.options)) : {},
        skipModelRefresh: true
      },
      false
    )
  ) {
    const msg = targetProvider
      ? `${agentLabel(targetAgentId)} 已应用 ${providerDisplayName(targetProvider)}（${binding?.defaultModelName}）`
      : `${agentLabel(targetAgentId)} 已停止接管并恢复原有配置`
    createMessage.success(msg)
    closeAgentConfig()
  } else if (
    form.value?.revision !==
    data.value.providers.find((item) => item.id === agentProviderId.value)
      ?.revision
  ) {
    // 启动前的刷新可能移除了原模型，重新填充可选项。
    await selectAgentProvider(false)
  }
}

function parseDraftModels() {
  const models = JSON.parse(form.value?.modelsJson || "[]")
  if (!Array.isArray(models)) throw new Error("模型详情必须为 JSON 数组")
  const names = new Set()
  return models.map((item) => {
    const model =
      typeof item === "string"
        ? {
            ...providerModels(form.value?.id).find(
              (model) => model.upstreamModelId === item
            ),
            upstreamModelId: item
          }
        : item
    if (
      !model ||
      typeof model.upstreamModelId !== "string" ||
      !model.upstreamModelId.trim()
    )
      throw new Error("请为每个模型填写 upstreamModelId")
    const name = model.upstreamModelId.trim()
    if (names.has(name)) throw new Error(`模型 ${name} 重复`)
    names.add(name)
    return {
      ...model,
      upstreamModelId: name,
      enabled: Boolean(model.enabled ?? true)
    }
  })
}

function updateDraftModelNames(value) {
  try {
    const names = [
      ...new Set(
        value
          .split(/[\r\n,;]+/)
          .map((item) => item.trim())
          .filter(Boolean)
      )
    ]
    const models = parseDraftModels()
    const next = models.map((item) => ({
      ...item,
      enabled: names.includes(item.upstreamModelId)
    }))
    for (const name of names) {
      if (!models.some((item) => item.upstreamModelId === name))
        next.push({ upstreamModelId: name, displayName: name, enabled: true })
    }
    form.value.modelsJson = JSON.stringify(next, null, 2)
  } catch (error) {
    createMessage.error(`请先修正模型详情：${error?.message || error}`)
  }
}

async function fetchEditorModels() {
  if (busy.value || !form.value) return
  if (!form.value.id)
    return createMessage.error("请先保存服务商，再获取上游模型")
  const editor = form.value
  busy.value = true
  fetchingModels.value = true
  try {
    const models = parseDraftModels()
    const previous = new Set(
      providerModels(editor.id).map((item) => item.upstreamModelId)
    )
    const detail = await serviceProviderApi.invoke("detail", { id: editor.id })
    if (detail.revision !== editor.revision)
      throw new Error("配置已被修改，请重新打开编辑后获取模型")
    if (
      editingActiveKey.value ||
      ["baseUrl", "proxy", "upstreamProtocol", "authMode"].some(
        (key) => editor[key] !== detail[key]
      ) ||
      JSON.stringify(JSON.parse(editor.headersJson)) !==
        JSON.stringify(detail.headers || {})
    )
      throw new Error("连接信息尚未保存，请先保存配置再获取模型")
    const result = await serviceProviderApi.invoke("fetch-models", {
      providerId: editor.id,
      agentVersion: agentVersion("codex")
    })
    data.value = await serviceProviderApi.invoke("state")
    const updated = data.value.providers.find((item) => item.id === editor.id)
    if (
      result.catalogRevision != null
        ? result.previousRevision !== editor.revision ||
          updated?.revision !== result.catalogRevision
        : updated?.revision !== editor.revision + 1
    )
      throw new Error(
        "获取模型期间配置已变化，请重新打开编辑，避免覆盖其他修改"
      )
    // 从草稿移除上游已撤下的模型，保留未保存的手工新增项和定价。
    const refreshed = providerModels(editor.id)
    const discovered = new Set(result.models?.map((item) => item.slug) || [])
    const added = refreshed.filter(
      (item) =>
        (!result.models || discovered.has(item.upstreamModelId)) &&
        !models.some((model) => model.upstreamModelId === item.upstreamModelId)
    )
    for (const model of models) {
      const snapshot = refreshed.find(
        (item) => item.upstreamModelId === model.upstreamModelId
      )
      if (snapshot && discovered.has(model.upstreamModelId)) {
        model.catalog = snapshot.catalog
        model.reasoning = snapshot.reasoning
        model.contextWindow ??= snapshot.contextWindow
        model.id ??= snapshot.id
      }
    }
    editor.modelsJson = JSON.stringify(
      [
        ...models.filter(
          (item) =>
            discovered.has(item.upstreamModelId) ||
            !previous.has(item.upstreamModelId)
        ),
        ...added
      ],
      null,
      2
    )
    editor.revision = updated.revision
    editorSnapshot.value = captureEditorSnapshot(editor)
    createMessage.success("已获取模型，保存后应用当前编辑")
  } catch (error) {
    createMessage.error(error?.message || String(error))
  } finally {
    fetchingModels.value = false
    busy.value = false
  }
}

// 按服务商大类切换：OpenAI 兼容下可选 Responses / Chat，Anthropic 协议固定为 /v1/messages。
const apiProviderCategory = computed({
  get() {
    return form.value?.upstreamProtocol === "anthropic" ? "anthropic" : "openai"
  },
  set(category) {
    if (!form.value || form.value.kind !== "api") return
    if (category === "anthropic") {
      form.value.upstreamProtocol = "anthropic"
      if (!form.value.id) form.value.authMode = "x-api-key"
    } else {
      if (form.value.upstreamProtocol === "anthropic") {
        form.value.upstreamProtocol = "responses"
      }
      form.value.authMode = "bearer"
    }
  }
})

// 原值直接显示，未编辑或清空的密钥沿用已有凭据。
function changedApiKey(key) {
  return key.apiKey === key.originalApiKey ? "" : key.apiKey.trim()
}

async function saveProvider() {
  try {
    const kind = form.value.kind
    const apiKeys = []
    if (kind === "api") {
      const seen = new Set()
      for (const key of form.value.keys) {
        const { name, logicalId } = key
        const apiKey = changedApiKey(key)
        if (!logicalId || seen.has(logicalId))
          throw new Error("API Key 标识不能为空或重复")
        seen.add(logicalId)
        if (!key.id && !apiKey) throw new Error(`请填写 ${name} 的密钥`)
        if (!key.id || apiKey || name !== key.originalName) {
          apiKeys.push({ logicalId, name, apiKey })
        }
      }
    }
    // 更换凭据时，原 Key 的模型草稿不能写入新 Key。
    const models =
      kind === "api" && !editingActiveKey.value ? parseDraftModels() : undefined
    const value = {
      id: form.value.id,
      revision: form.value.revision,
      name: form.value.name,
      icon: form.value.icon,
      kind: form.value.kind,
      baseUrl: form.value.baseUrl,
      proxy: form.value.proxy,
      note: form.value.note,
      enabled: form.value.enabled,
      upstreamProtocol:
        form.value.kind !== "api" ? "responses" : form.value.upstreamProtocol,
      authMode:
        form.value.kind === "api" && form.value.upstreamProtocol === "anthropic"
          ? form.value.authMode || "x-api-key"
          : "bearer",
      headers: JSON.parse(form.value.headersJson),
      apiKeys,
      models,
      routes: JSON.parse(form.value.routesJson)
    }
    if (!Array.isArray(value.routes))
      throw new Error("模型和别名必须为 JSON 数组")
    if (await perform("save", value)) {
      form.value = null
      providerTab.value = kind === "api" ? "api" : "codex_account"
    }
  } catch (error) {
    createMessage.error(error?.message || String(error))
  }
}

function openCompatibilityTest(provider) {
  if (busy.value) return
  if (!provider?.enabled || !provider.hasCredential)
    return createMessage.error("请先恢复服务商可用状态并配置凭据")
  // 测试只读取已检测并授权的 Agent，不改写客户端配置。
  const agent = detectedAgents.value.find((item) =>
    data.value.bindings.some(
      (binding) =>
        binding.providerId === provider.id &&
        binding.agentType === item.id &&
        binding.enabled
    )
  )
  if (!agent)
    return createMessage.error("请先在 Agent 列表配置此来源，再运行兼容性测试")
  detailProviderId.value = ""
  managerProviderId.value = provider.id
  showGatewayManager.value = false
  compatibilityForm.value = {
    providerId: provider.id,
    agentType: agent.id,
    modelId: ""
  }
  updateTestAgent()
}

function closeCompatibilityTest() {
  compatibilityForm.value = null
  showGatewayManager.value = true
}

function updateTestAgent() {
  const binding = data.value.bindings.find(
    (item) =>
      item.providerId === compatibilityForm.value.providerId &&
      item.agentType === compatibilityForm.value.agentType
  )
  // 默认模型可能属于此前选中的 Key。
  const models = providerModels(compatibilityForm.value.providerId).filter(
    (item) => item.enabled
  )
  compatibilityForm.value.modelId =
    models.find((item) => item.id === binding?.defaultModelId)?.id ||
    models[0]?.id ||
    ""
}

async function removeProvider() {
  if (
    await perform("delete", {
      id: deleteProvider.value.id,
      revision: deleteProvider.value.revision
    })
  )
    deleteProvider.value = null
}

async function showBackup(id) {
  try {
    backup.value = await serviceProviderApi.invoke("file-backup", { id })
  } catch (error) {
    createMessage.error(error?.message || String(error))
  }
}
</script>

<style scoped lang="less">
.service-center {
  display: flex;
  height: 100%;
  flex-direction: column;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
  background: var(--color-panel);
  :deep(.base-modal__panel) {
    max-width: calc(100vw - 48px);
  }
  .provider-detail-modal {
    :deep(.base-modal__panel) {
      height: min(820px, calc(100vh - 48px));
    }
    :deep(.base-modal__header) {
      flex: none;
    }
  }
  .btn,
  :deep(.official-overview .official-button),
  :deep(.service-overview .service-overview-button) {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    padding: 7px 12px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
    font-size: 13px;
    cursor: pointer;
    &:disabled {
      opacity: 0.5;
      cursor: default;
    }
    &.btn-primary {
      background: var(--color-primary-solid);
      color: white;
      border-color: var(--color-primary-solid);
    }
    &.btn-danger {
      background: var(--color-danger);
      color: white;
      border-color: var(--color-danger);
    }
  }
  .input {
    width: 100%;
    padding: 8px 10px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel);
    color: var(--color-text);
    font: inherit;
    font-size: 13px;
  }
  .provider-toolbar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 58px;
    padding: 0 14px;
    border-bottom: 1px solid var(--color-line);
    .provider-tabs {
      display: flex;
      gap: 4px;
      padding: 4px;
      border-radius: 12px;
      background: var(--color-panel-soft);
      .provider-tab {
        display: inline-flex;
        align-items: center;
        gap: 7px;
        height: 38px;
        padding: 0 16px;
        border: 0;
        border-radius: 10px;
        background: transparent;
        color: var(--color-text-muted);
        font: inherit;
        font-family:
          "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC",
          "Noto Sans SC", sans-serif;
        line-height: 1;
        cursor: pointer;
        white-space: nowrap;
        &.provider-tab-active {
          background: var(--color-panel);
          color: var(--color-text);
        }
      }
    }
    .toolbar-actions {
      display: flex;
      flex: none;
      gap: 8px;
      align-items: center;
      .toolbar-button {
        position: relative;
        display: inline-flex;
        align-items: center;
        justify-content: center;
        width: 38px;
        height: 38px;
        padding: 0;
        border: 1px solid var(--color-line);
        border-radius: 12px;
        background: var(--color-panel);
        color: var(--color-text-muted);
        cursor: pointer;
        &:disabled {
          opacity: 0.55;
          cursor: default;
        }
        &:hover {
          background: var(--color-panel-soft);
          color: var(--color-text);
        }
        &.toolbar-button-selected {
          border-color: var(--color-warning-line);
          background: var(--color-warning-soft);
          color: var(--color-warning);
        }
        &.toolbar-add {
          border-color: var(--color-primary-solid);
          background: var(--color-primary-solid);
          color: #fff;
        }
        .toolbar-count {
          position: absolute;
          top: -6px;
          right: -6px;
          min-width: 18px;
          height: 18px;
          padding: 0 4px;
          border: 2px solid var(--color-panel);
          border-radius: 999px;
          background: var(--color-primary-solid);
          color: #fff;
          font-size: var(--font-size-xs);
          line-height: 14px;
        }
      }
    }
  }
  .notice {
    padding: 12px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    margin: 0;
  }
  .section-title {
    margin: 0;
    font-size: 16px;
  }
  .muted {
    color: var(--color-text-muted);
    font-size: 13px;
  }
  .agent-list {
    display: flex;
    flex: 1;
    min-height: 0;
    flex-direction: column;
    gap: 12px;
    padding: 14px;
    overflow-y: auto;
    .agent-card {
      display: flex;
      flex: none;
      align-items: center;
      gap: 16px;
      padding: 20px;
      border: 1px solid var(--color-line);
      border-radius: 12px;
      background: var(--color-panel);
      .agent-avatar {
        display: grid;
        flex: none;
        width: 44px;
        height: 44px;
        border: 1px solid var(--color-line);
        border-radius: 12px;
        background: var(--color-panel-soft);
        color: var(--color-text);
        place-items: center;
        .agent-icon {
          width: 28px;
          height: 28px;
        }
      }
      .agent-main {
        display: flex;
        flex: 1;
        min-width: 0;
        flex-direction: column;
        gap: 7px;
        .agent-heading {
          display: flex;
          align-items: center;
          gap: 10px;
          .agent-name {
            color: var(--color-text);
            font-size: var(--font-size-lg);
          }
          .agent-version {
            color: var(--color-text-soft);
            font-size: var(--font-size-xs);
          }
        }
        .agent-source {
          display: flex;
          align-items: center;
          gap: 6px;
          color: var(--color-text-muted);
          font-size: var(--font-size-base);
          .agent-source-dot {
            width: 6px;
            height: 6px;
            border-radius: 50%;
            background: var(--color-success);
          }
        }
        .agent-path {
          overflow: hidden;
          color: var(--color-text-soft);
          font-size: var(--font-size-xs);
          text-overflow: ellipsis;
          white-space: nowrap;
        }
      }
      .agent-config-button {
        display: inline-flex;
        flex: none;
        align-items: center;
        gap: 8px;
        min-height: 36px;
        padding: 0 12px;
        border: 1px solid var(--color-line);
        border-radius: 9px;
        background: var(--color-panel-soft);
        color: var(--color-text);
        font: inherit;
        cursor: pointer;
        transition:
          border-color 0.18s ease,
          background 0.18s ease;
        &:hover {
          border-color: var(--color-info-line);
          background: var(--color-primary-soft);
          color: var(--color-primary);
        }
        &:disabled {
          opacity: 0.5;
          cursor: default;
        }
      }
      .agent-actions {
        display: flex;
        flex: none;
        align-items: center;
        gap: 8px;
        .agent-settings-button {
          display: inline-flex;
          flex: none;
          align-items: center;
          justify-content: center;
          width: 36px;
          height: 36px;
          padding: 0;
          border: 1px solid var(--color-line);
          border-radius: 9px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          cursor: pointer;
          transition:
            border-color 0.18s ease,
            background 0.18s ease,
            color 0.18s ease;
          &:hover:not(:disabled) {
            border-color: var(--color-info-line);
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }
          &:disabled {
            opacity: 0.5;
            cursor: default;
          }
        }
      }
    }
  }
  .quick-switch-wrap,
  .quick-apply-wrap {
    position: relative;
    display: inline-flex;
    align-items: center;
  }
  .agent-switch-trigger {
    box-sizing: border-box;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 170px;
    max-width: 240px;
    height: 36px;
    padding: 0 10px 0 12px;
    border: 1px solid var(--color-line);
    border-radius: 9px;
    background: var(--color-panel-soft);
    color: var(--color-text);
    font: inherit;
    font-size: var(--font-size-sm);
    line-height: 1;
    cursor: pointer;
    transition:
      border-color 0.18s ease,
      background 0.18s ease;
    &:hover:not(:disabled),
    &.agent-switch-trigger-open {
      border-color: var(--color-info-line);
      background: var(--color-panel);
    }
    &.agent-switch-trigger-active {
      background: var(--color-panel);
    }
    &:disabled {
      opacity: 0.55;
      cursor: default;
    }
    .switch-trigger-icon {
      display: block;
      flex: none;
      width: 16px;
      height: 16px;
      margin-top: 1px;
      object-fit: contain;
    }
    .switch-trigger-label {
      display: block;
      flex: 1;
      min-width: 0;
      height: 18px;
      overflow: hidden;
      line-height: 18px;
      padding-top: 1px;
      text-align: left;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .switch-trigger-arrow {
      display: block;
      flex: none;
      width: 15px;
      height: 15px;
      color: var(--color-text-muted);
    }
    .switch-spinning {
      display: block;
      flex: none;
      width: 15px;
      height: 15px;
      color: var(--color-primary);
      animation: quota-refresh-spin 0.9s linear infinite;
    }
  }
  .provider-apply-button {
    gap: 5px;
    height: 32px;
    padding: 0 10px;
    border-radius: 8px;
    font-size: var(--font-size-xs);
  }
  .switch-popover,
  .apply-popover {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    z-index: 40;
    min-width: 260px;
    max-width: 320px;
    border: 1px solid var(--color-line);
    border-radius: 12px;
    background: var(--color-panel);
    box-shadow: 0 14px 36px rgba(15, 23, 42, 0.14);
    overflow: hidden;
  }
  .apply-popover {
    min-width: 190px;
    padding: 6px;
  }
  .switch-search {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border-bottom: 1px solid var(--color-line);
    .switch-search-icon {
      flex: none;
      color: var(--color-text-soft);
    }
    .switch-search-input {
      flex: 1;
      min-width: 0;
      border: 0;
      background: transparent;
      color: var(--color-text);
      font: inherit;
      font-size: var(--font-size-sm);
      outline: none;
    }
  }
  .switch-popover-list {
    max-height: 280px;
    padding: 6px;
    overflow-y: auto;
  }
  .switch-group {
    display: flex;
    flex-direction: column;
    gap: 2px;
    & + .switch-group {
      margin-top: 6px;
      padding-top: 6px;
      border-top: 1px solid var(--color-line);
    }
    .switch-group-label {
      padding: 4px 8px;
      color: var(--color-text-soft);
      font-size: var(--font-size-xs);
    }
  }
  .switch-option {
    display: flex;
    width: 100%;
    align-items: center;
    gap: 8px;
    padding: 7px 8px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--color-text);
    font: inherit;
    font-size: var(--font-size-sm);
    text-align: left;
    cursor: pointer;
    &:hover:not(:disabled) {
      background: var(--color-panel-soft);
    }
    &:disabled {
      opacity: 0.45;
      cursor: default;
    }
    &.switch-option-active {
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }
    &.switch-option-danger {
      color: var(--color-danger);
      &:hover:not(:disabled) {
        background: var(--color-danger-soft);
      }
    }
    .switch-option-icon {
      display: block;
      flex: none;
      width: 16px;
      height: 16px;
      object-fit: contain;
    }
    .switch-option-fallback {
      display: block;
      flex: none;
      color: var(--color-text-muted);
    }
    .switch-option-name {
      display: block;
      flex: 1;
      min-width: 0;
      overflow: hidden;
      line-height: 1.25;
      padding-top: 1px;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .switch-option-badge {
      flex: none;
      padding: 1px 6px;
      border-radius: 999px;
      font-size: 11px;
      &.switch-option-badge-success {
        background: var(--color-success-soft);
        color: var(--color-success);
      }
      &.switch-option-badge-warning {
        background: var(--color-warning-soft);
        color: var(--color-warning);
      }
      &.switch-option-badge-danger {
        background: var(--color-danger-soft);
        color: var(--color-danger);
      }
      &.switch-option-badge-muted {
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
      }
    }
    .switch-option-check {
      flex: none;
      color: var(--color-primary);
    }
  }
  .switch-empty {
    margin: 0;
    padding: 14px 8px;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    text-align: center;
  }
  .switch-popover-footer {
    padding: 6px;
    border-top: 1px solid var(--color-line);
  }
  .detail-agent-actions {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
  }
  .create-options {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding: 4px 0;
    .create-option {
      display: flex;
      align-items: center;
      gap: 14px;
      padding: 16px;
      border: 1px solid var(--color-line);
      border-radius: 10px;
      background: var(--color-panel);
      color: var(--color-text-muted);
      font: inherit;
      text-align: left;
      cursor: pointer;
      &:hover {
        border-color: var(--color-info-line);
        background: var(--color-panel-soft);
      }
      .create-icon {
        width: 28px;
        height: 28px;
      }
      .create-description {
        display: flex;
        flex: 1;
        flex-direction: column;
        gap: 5px;
        .create-label {
          color: var(--color-text);
        }
        .create-hint {
          color: var(--color-text-soft);
          font-size: var(--font-size-xs);
        }
      }
    }
  }
  .provider-list {
    display: flex;
    flex: 1;
    min-height: 0;
    padding: 14px;
    flex-direction: column;
    gap: 10px;
    overflow-x: hidden;
    overflow-y: auto;
    .provider-card {
      display: flex;
      flex: none;
      align-items: center;
      gap: 14px;
      padding: 18px 18px 16px 12px;
      border: 1px solid var(--color-line);
      border-radius: 12px;
      background: var(--color-panel);
      transition:
        border-color 0.18s ease,
        background 0.18s ease;
      &:hover {
        border-color: var(--color-info-line);
      }
      &.provider-card-disabled {
        border-color: var(--color-line-strong);
        background: var(--color-panel-soft);
        opacity: 0.72;
      }
      &.provider-card-error {
        border-color: var(--color-danger-line);
      }
      .provider-avatar {
        display: flex;
        flex: none;
        align-items: center;
        justify-content: center;
        width: 32px;
        height: 32px;
        border: 1px solid var(--color-line);
        border-radius: 12px;
        background: var(--color-panel-soft);
        color: var(--color-text);
        .provider-avatar-icon {
          width: 22px;
          height: 22px;
        }
      }
      .provider-main {
        display: flex;
        flex: 1;
        min-width: 0;
        flex-direction: column;
        gap: 8px;
        .provider-account-error {
          display: flex;
          align-items: flex-start;
          gap: 6px;
          margin: 0;
          color: var(--color-danger);
          font-size: var(--font-size-sm);
          overflow-wrap: anywhere;
        }
        .provider-title {
          display: flex;
          min-width: 0;
          align-items: center;
          gap: 8px;
          .provider-name {
            overflow: hidden;
            min-width: 0;
            font-size: var(--font-size-lg);
            text-overflow: ellipsis;
            white-space: nowrap;
          }
          .provider-tag {
            display: inline-flex;
            flex: none;
            box-sizing: border-box;
            height: 21px;
            align-items: center;
            justify-content: center;
            padding: 0 8px 1px;
            border: 1px solid var(--color-success-line);
            border-radius: 999px;
            background: var(--color-success-soft);
            color: var(--color-success);
            font-family:
              "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC",
              "Noto Sans SC", sans-serif;
            font-size: var(--font-size-xs);
            line-height: 1;
            white-space: nowrap;
            &.provider-gpt-tag,
            &.provider-plan-tag {
              border-color: var(--color-primary-solid);
              background: var(--color-primary-soft);
              color: var(--color-primary);
            }
            &.provider-google-tag {
              border-color: rgba(139, 92, 246, 0.45);
              background: rgba(139, 92, 246, 0.1);
              color: #8b5cf6;
            }
            &.provider-workbuddy-tag {
              border-color: var(--color-success-line);
              background: var(--color-success-soft);
              color: var(--color-success);
            }
            &.disabled-tag {
              border-color: var(--color-line-strong);
              background: var(--color-panel-soft);
              color: var(--color-text-muted);
            }
            &.missing-tag {
              border-color: var(--color-warning-line);
              background: var(--color-warning-soft);
              color: var(--color-warning);
            }
          }
          .running-agent-tag {
            display: inline-flex;
            flex: none;
            align-items: center;
            gap: 5px;
            padding: 2px 7px;
            border-radius: 5px;
            background: var(--color-success-soft);
            color: var(--color-success);
            font-size: var(--font-size-xs);
            .running-agent-dot {
              width: 5px;
              height: 5px;
              border-radius: 50%;
              background: currentColor;
            }
          }
        }
        .provider-note,
        .provider-url,
        .provider-meta {
          overflow: hidden;
          color: var(--color-text-muted);
          font-size: var(--font-size-base);
          text-overflow: ellipsis;
          white-space: nowrap;
        }
        .provider-url {
          color: var(--color-primary);
        }
        .provider-meta {
          font-size: var(--font-size-xs);
        }
        .quota-group-name {
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
        }
        .quota-status {
          display: flex;
          align-items: center;
          gap: 8px;
          .quota-placeholder {
            width: 44px;
            height: 6px;
            flex: none;
            border-radius: 999px;
            background: linear-gradient(
              100deg,
              var(--color-panel-soft) 20%,
              var(--color-info-line) 50%,
              var(--color-panel-soft) 80%
            );
            background-size: 200% 100%;
            animation: quota-loading 1.2s linear infinite;
          }
        }
        .quota-list {
          display: flex;
          flex-wrap: wrap;
          gap: 12px;
          .quota-item {
            --quota-color: #12b981;
            --quota-bg: #f6fffb;
            display: flex;
            flex: 0 1 212px;
            min-width: 0;
            flex-direction: column;
            gap: 7px;
            padding: 8px 10px 10px;
            border: 1px solid var(--color-line);
            border-radius: 7px;
            background: var(--quota-bg);
            &.quota-warning {
              --quota-color: #f59e0b;
              --quota-bg: var(--color-warning-soft);
            }
            &.quota-danger {
              --quota-color: var(--color-danger);
              --quota-bg: var(--color-danger-soft);
            }
            &.quota-unknown {
              --quota-color: var(--color-text-soft);
              --quota-bg: var(--color-panel-soft);
            }
            .quota-heading {
              display: flex;
              align-items: center;
              gap: 7px;
              color: var(--color-text-muted);
              font-size: var(--font-size-sm);
              .quota-icon {
                width: 18px;
                height: 18px;
                flex: none;
                border: 4px solid var(--quota-color);
                border-radius: 50%;
              }
              .quota-name {
                overflow: hidden;
                text-overflow: ellipsis;
                white-space: nowrap;
              }
            }
            .quota-track {
              height: 7px;
              overflow: hidden;
              border-radius: 999px;
              background: var(--color-success-soft);
              .quota-fill {
                transition: width 0.45s ease;
                display: block;
                height: 100%;
                border-radius: inherit;
                background: var(--quota-color);
              }
            }
            &.quota-refreshing .quota-track {
              background-image: linear-gradient(
                100deg,
                transparent 20%,
                var(--quota-color) 50%,
                transparent 80%
              );
              background-size: 200% 100%;
              animation: quota-loading 1.2s linear infinite;
            }
            &.quota-refreshing .quota-fill {
              opacity: 0.45;
            }
            .quota-meta {
              display: flex;
              align-items: center;
              justify-content: flex-end;
              gap: 6px;
              color: var(--color-text-muted);
              font-size: var(--font-size-sm);
              .quota-value {
                flex: none;
                color: var(--quota-color);
                font-size: var(--font-size-lg);
                font-variant-numeric: tabular-nums;
                line-height: 1;
              }
              .quota-reset {
                min-width: 0;
                overflow: hidden;
                text-overflow: ellipsis;
                white-space: nowrap;
              }
            }
          }
        }
      }
      .provider-actions {
        display: flex;
        flex: none;
        flex-direction: column;
        align-items: flex-end;
        gap: 12px;
        .provider-reauth-button {
          gap: 6px;
          color: var(--color-primary);
          border-color: var(--color-primary);
        }
        .icon-actions {
          display: flex;
          align-items: center;
          gap: 18px;
          padding-right: 3px;
          .icon-button {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            padding: 2px;
            border: 0;
            border-radius: 4px;
            background: transparent;
            color: var(--color-text-muted);
            cursor: pointer;
            &:hover {
              color: var(--color-primary);
              background: var(--color-primary-soft);
            }
            &.icon-warning:hover {
              color: var(--color-warning);
              background: var(--color-warning-soft);
            }
            &.icon-danger:hover {
              color: var(--color-danger);
              background: var(--color-danger-soft);
            }
            &:disabled {
              opacity: 0.55;
              cursor: default;
            }
            &.icon-button-refreshing {
              opacity: 1;
              .quota-refresh-icon {
                animation: quota-refresh-spin 1s linear infinite;
              }
            }
          }
        }
      }
    }
  }
  .provider-empty {
    display: flex;
    min-height: 220px;
    align-items: center;
    justify-content: center;
    padding: 20px;
    border: 1px dashed var(--color-line);
    border-radius: 14px;
    color: var(--color-text-muted);
    text-align: center;
  }
  .provider-detail {
    display: flex;
    min-height: 0;
    flex-direction: column;
    gap: 18px;
    padding-top: 12px;
    overflow: auto;
  }
  .card-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .provider-detail {
    flex: 1;
    overflow: hidden;
    .detail-tabs {
      display: flex;
      flex: none;
      gap: 8px;
      border-bottom: 1px solid var(--color-line);
      .detail-tab {
        padding: 10px 14px;
        border: 0;
        border-bottom: 2px solid transparent;
        background: transparent;
        color: var(--color-text-muted);
        font: inherit;
        cursor: pointer;
        &.detail-tab-active {
          border-bottom-color: var(--color-primary);
          color: var(--color-primary);
        }
      }
    }
    .official-overview,
    .service-overview {
      flex: 1;
      min-height: 0;
      overflow: auto;
      padding-right: 4px;
    }
    .btn {
      flex: none;
      gap: 6px;
      white-space: nowrap;
      &:focus-visible {
        outline: 2px solid var(--color-primary);
        outline-offset: 2px;
      }
    }
    .detail-panel {
      display: flex;
      flex: 1;
      min-height: 0;
      flex-direction: column;
      gap: 16px;
      .detail-panel-heading {
        display: flex;
        align-items: center;
        flex: none;
        justify-content: space-between;
        gap: 16px;
        padding: 16px 18px;
        border: 1px solid var(--color-line);
        border-radius: 12px;
        background: var(--color-panel-soft);
        .detail-panel-title {
          display: flex;
          min-width: 0;
          align-items: center;
          gap: 12px;
          .detail-panel-icon {
            display: flex;
            flex: none;
            width: 42px;
            height: 42px;
            align-items: center;
            justify-content: center;
            border: 1px solid var(--color-line);
            border-radius: 10px;
            background: var(--color-panel);
            color: var(--color-primary);
          }
          .detail-panel-copy {
            display: flex;
            min-width: 0;
            flex-direction: column;
            gap: 5px;
            .detail-panel-name {
              margin: 0;
              font-size: var(--font-size-lg);
            }
            .detail-panel-caption {
              margin: 0;
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
            }
          }
        }
      }
      .detail-status {
        display: inline-flex;
        flex: none;
        align-items: center;
        gap: 6px;
        padding: 4px 8px;
        border-radius: 6px;
        background: var(--color-panel-soft);
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);
        white-space: nowrap;
        &.detail-status-success {
          background: var(--color-success-soft);
          color: var(--color-success);
        }
        &.detail-status-warning {
          background: var(--color-warning-soft);
          color: var(--color-warning);
        }
        .detail-status-dot {
          width: 5px;
          height: 5px;
          border-radius: 50%;
          background: currentColor;
        }
      }
      .detail-panel-body {
        display: flex;
        flex: 1;
        min-height: 0;
        flex-direction: column;
        gap: 12px;
        overflow: auto;
        scrollbar-gutter: stable;
        &.detail-panel-body-empty {
          overflow: hidden;
          scrollbar-gutter: auto;
        }
        .detail-key-table {
          flex: none;
          width: 100%;
          table-layout: fixed;
          border-spacing: 0;
          font-size: var(--font-size-sm);
          .detail-key-cell {
            padding: 16px 14px;
            border-bottom: 1px solid var(--color-line);
            color: var(--color-text);
            text-align: left;
            vertical-align: middle;
            overflow-wrap: anywhere;
            &.detail-key-identity {
              width: 30%;
            }
            &.detail-key-state {
              width: 14%;
            }
            &.detail-key-actions {
              width: 31%;
              text-align: right;
            }
            .detail-key-name {
              display: block;
              line-height: 1.6;
            }
            .detail-key-secondary {
              display: block;
              margin-top: 4px;
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              line-height: 1.6;
            }
            .detail-key-fingerprint {
              padding: 4px 6px;
              border-radius: 5px;
              background: var(--color-panel-soft);
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
            }
            .detail-key-buttons {
              display: flex;
              flex-wrap: wrap;
              justify-content: flex-end;
              gap: 8px;
              .detail-revoke-button {
                color: var(--color-danger);
              }
            }
          }
          .detail-key-head {
            .detail-key-cell {
              position: sticky;
              top: 0;
              z-index: 1;
              padding-top: 12px;
              padding-bottom: 12px;
              background: var(--color-panel-soft);
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
            }
          }
          .detail-key-body {
            .detail-key-current {
              background: var(--color-primary-soft);
            }
          }
        }
        .detail-agent-card {
          flex: none;
          padding: 18px;
          border: 1px solid var(--color-line);
          border-radius: 12px;
          background: var(--color-panel);
          .detail-agent-heading {
            display: flex;
            align-items: center;
            gap: 12px;
            .detail-agent-identity {
              display: flex;
              flex: 1;
              min-width: 0;
              align-items: center;
              gap: 12px;
              .detail-agent-avatar {
                display: flex;
                flex: none;
                width: 40px;
                height: 40px;
                align-items: center;
                justify-content: center;
                border-radius: 10px;
                background: var(--color-panel-soft);
                color: var(--color-primary);
                .detail-agent-icon {
                  width: 25px;
                  height: 25px;
                }
              }
              .detail-agent-copy {
                display: flex;
                min-width: 0;
                flex-direction: column;
                gap: 5px;
                .detail-agent-name {
                  margin: 0;
                  font-size: var(--font-size-base);
                  overflow-wrap: anywhere;
                }
                .detail-agent-type {
                  color: var(--color-text-muted);
                  font-size: var(--font-size-xs);
                  overflow-wrap: anywhere;
                }
              }
            }
          }
          .detail-agent-fields {
            display: flex;
            flex-wrap: wrap;
            gap: 14px 24px;
            margin: 16px 0 0;
            padding-top: 16px;
            border-top: 1px solid var(--color-line);
            .detail-agent-field {
              display: flex;
              flex: 1;
              min-width: 0;
              gap: 12px;
              font-size: var(--font-size-sm);
              &.detail-agent-path {
                flex: none;
                width: 100%;
              }
              .detail-agent-label {
                flex: none;
                width: 72px;
                color: var(--color-text-muted);
              }
              .detail-agent-value {
                min-width: 0;
                margin: 0;
                color: var(--color-text);
                overflow-wrap: anywhere;
                .detail-agent-config {
                  font-size: var(--font-size-xs);
                  line-height: 1.6;
                }
              }
            }
          }
          .detail-agent-error {
            display: flex;
            align-items: flex-start;
            gap: 8px;
            margin: 16px 0 0;
            padding: 10px 12px;
            border-radius: 8px;
            background: var(--color-danger-soft);
            color: var(--color-danger);
            font-size: var(--font-size-xs);
            line-height: 1.6;
            overflow-wrap: anywhere;
          }
        }
        .detail-empty {
          display: flex;
          flex: 1;
          min-height: 0;
          flex-direction: column;
          align-items: center;
          justify-content: center;
          padding: 24px;
          text-align: center;
          .detail-empty-icon {
            display: flex;
            width: 72px;
            height: 72px;
            align-items: center;
            justify-content: center;
            border: 1px solid var(--color-line);
            border-radius: 20px;
            background: var(--color-panel-soft);
            color: var(--color-text-soft);
          }
          .detail-empty-title {
            margin: 20px 0 8px;
            color: var(--color-text);
            font-size: var(--font-size-lg);
          }
          .detail-empty-description {
            max-width: 360px;
            margin: 0 0 20px;
            color: var(--color-text-muted);
            font-size: var(--font-size-sm);
            line-height: 1.8;
          }
        }
      }
      .detail-panel-hint {
        display: flex;
        flex: none;
        align-items: center;
        gap: 7px;
        margin: 0;
        padding-top: 12px;
        border-top: 1px solid var(--color-line);
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
      }
    }
  }
  .agent-config-modal {
    :deep(.base-modal__panel) {
      width: 1060px;
      max-width: 100%;
      border-radius: 16px;
    }

    :deep(.base-modal__header) {
      padding: 24px 28px 20px;
    }

    :deep(.base-modal__content) {
      padding: 0;
    }

    .agent-config-form {
      display: flex;
      flex: 1;
      min-height: 0;
      flex-direction: column;

      .agent-config-body {
        min-height: 0;
        padding: 4px 28px 24px;
        overflow-y: auto;
        scrollbar-gutter: stable;

        :deep(.agent-select) {
          position: relative;
          display: block;
          min-width: 0;

          .input {
            width: 100%;
            min-width: 0;
            box-sizing: border-box;
            padding-right: 40px;
            appearance: none;
            text-overflow: ellipsis;
          }

          .agent-select-arrow {
            position: absolute;
            top: 50%;
            right: 12px;
            color: var(--color-text-muted);
            pointer-events: none;
            transform: translateY(-50%);
          }

          .input:disabled + .agent-select-arrow {
            color: var(--color-text-soft);
          }
        }

        .agent-source-field {
          display: flex;
          min-width: 0;
          flex-direction: column;
          gap: 8px;
          font-size: var(--font-size-sm);

          .input {
            box-sizing: border-box;
            min-width: 0;
            height: 42px;
            padding: 8px 40px 8px 12px;
            border-radius: 8px;
            font-size: inherit;

            &:focus-visible {
              border-color: var(--color-primary);
              outline: 2px solid var(--color-info-line);
              outline-offset: 1px;
            }

            &:disabled {
              color: var(--color-text-soft);
              cursor: not-allowed;
            }
          }
        }

        .agent-config-empty {
          margin: 16px 0 0;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
        }
      }

      .agent-config-footer {
        display: flex;
        flex: none;
        flex-wrap: wrap;
        align-items: center;
        justify-content: space-between;
        gap: 12px 24px;
        padding: 18px 28px;
        border-top: 1px solid var(--color-line);
        background: var(--color-panel);

        .agent-config-hint {
          display: flex;
          align-items: center;
          gap: 8px;
          margin: 0;
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
        }

        .agent-config-actions {
          display: flex;
          flex: none;
          gap: 10px;
          margin-left: auto;

          .btn {
            min-height: 40px;
            padding: 0 18px;
            border-radius: 8px;
            font-size: var(--font-size-sm);

            &:focus-visible {
              outline: 2px solid var(--color-primary);
              outline-offset: 2px;
            }
          }
        }
      }
    }
  }
  .antigravity-config-modal,
  .wb-client-config-modal {
    :deep(.base-modal__panel) {
      width: 600px;
    }
  }
  .wb-client-config-modal {
    :deep(.base-modal__panel) {
      width: 640px;
    }
    .wb-switch-body {
      display: flex;
      flex-direction: column;
      gap: 18px;
      padding-top: 2px;
      padding-bottom: 22px;
      scrollbar-gutter: auto;
    }
    .wb-client-meta {
      display: flex;
      flex-direction: column;
      gap: 10px;
      padding: 14px 16px;
      border: 1px solid var(--color-line);
      border-radius: 10px;
      background: var(--color-panel-soft);
      .wb-client-meta-head {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        min-width: 0;
        .wb-client-status-group {
          display: flex;
          align-items: center;
          gap: 10px;
          min-width: 0;
        }
        .wb-status-pill {
          display: inline-flex;
          flex: none;
          align-items: center;
          gap: 6px;
          height: 24px;
          padding: 0 9px;
          border-radius: 999px;
          font-family:
            "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC",
            "Noto Sans SC", sans-serif;
          font-size: 12px;
          line-height: 1;
          .wb-status-dot {
            width: 6px;
            height: 6px;
            border-radius: 50%;
            background: currentColor;
          }
          &.is-running {
            background: var(--color-success-soft);
            color: var(--color-success);
          }
          &.is-idle {
            border: 1px solid var(--color-line);
            background: var(--color-panel);
            color: var(--color-text-muted);
          }
        }
        .wb-client-identity {
          overflow: hidden;
          color: var(--color-text);
          font-size: 13.5px;
          font-weight: 600;
          text-overflow: ellipsis;
          white-space: nowrap;
        }
        .wb-format-badge {
          display: inline-flex;
          flex: none;
          align-items: center;
          height: 24px;
          padding: 0 9px;
          border: 1px solid var(--color-line);
          border-radius: 6px;
          background: var(--color-panel);
          color: var(--color-text-muted);
          font-family:
            "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC",
            "Noto Sans SC", sans-serif;
          font-size: 12px;
          line-height: 1;
          &.is-ready {
            border-color: var(--color-success-line, #a9e5bd);
            background: var(--color-success-soft, #eaf8ef);
            color: var(--color-success, #17803d);
          }
          &.is-encrypted {
            border-color: var(--color-warning-line, #fde68a);
            background: var(--color-warning-soft, rgba(245, 158, 11, 0.12));
            color: var(--color-warning, #b45309);
          }
        }
      }
      .wb-client-meta-path {
        display: flex;
        align-items: center;
        gap: 10px;
        min-width: 0;
        padding-top: 10px;
        border-top: 1px solid var(--color-line);
        .wb-client-meta-label {
          flex: none;
          font-size: 12px;
          color: var(--color-text-muted);
        }
        .wb-client-path {
          overflow: hidden;
          min-width: 0;
          font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
          font-size: 12px;
          color: var(--color-text-muted);
          text-overflow: ellipsis;
          white-space: nowrap;
        }
      }
    }
    .wb-switch-field {
      .wb-switch-label {
        font-size: 13px;
        font-weight: 600;
        color: var(--color-text);
      }
      .input {
        font-family:
          "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC",
          "Noto Sans SC", sans-serif;
        font-size: 13.5px;
      }
    }
    .wb-switch-options {
      overflow: hidden;
      border: 1px solid var(--color-line);
      border-radius: 10px;
      background: var(--color-panel);
      .wb-switch-option {
        display: flex;
        align-items: flex-start;
        gap: 10px;
        padding: 12px 14px;
        cursor: pointer;
        transition: background 0.15s ease;
        &:hover {
          background: var(--color-panel-soft);
        }
        & + .wb-switch-option {
          border-top: 1px solid var(--color-line);
        }
        &.is-warning {
          background: color-mix(
            in srgb,
            var(--color-warning-soft, rgba(245, 158, 11, 0.12)) 55%,
            var(--color-panel)
          );
          &:hover {
            background: var(--color-warning-soft, rgba(245, 158, 11, 0.12));
          }
          .wb-switch-option-title {
            color: var(--color-warning, #b45309);
          }
        }
        input {
          flex: none;
          width: 15px;
          height: 15px;
          margin: 2px 0 0;
          accent-color: var(--color-primary-solid, var(--color-primary));
          cursor: pointer;
        }
        .wb-switch-option-copy {
          display: flex;
          min-width: 0;
          flex-direction: column;
          gap: 3px;
        }
        .wb-switch-option-title {
          font-size: 13px;
          font-weight: 500;
          color: var(--color-text);
          line-height: 1.4;
        }
        .wb-switch-option-desc {
          font-size: 12px;
          color: var(--color-text-muted);
          line-height: 1.5;
          code {
            padding: 1px 4px;
            border: 1px solid var(--color-line);
            border-radius: 4px;
            background: var(--color-panel-soft);
            color: var(--color-text);
            font-family:
              ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
            font-size: 11.5px;
          }
        }
      }
    }
    .wb-switch-footer {
      flex-wrap: nowrap;
      .agent-config-hint {
        min-width: 0;
        flex: 1;
        line-height: 1.4;
        :deep(svg) {
          display: block;
          flex-shrink: 0;
        }
      }
      .agent-config-actions {
        gap: 8px;
        .btn {
          display: inline-flex;
          align-items: center;
          justify-content: center;
          gap: 5px;
          min-height: 36px;
          padding: 0 14px;
          font-family:
            "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC",
            "Noto Sans SC", sans-serif;
          font-size: 13px;
          line-height: 1;
          white-space: nowrap;
          :deep(svg) {
            display: block;
            flex-shrink: 0;
          }
          span {
            display: inline-flex;
            align-items: center;
            line-height: 1;
          }
        }
      }
    }
  }
  .provider-form {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 16px 0 0;
    min-height: 0;
    overflow: auto;
    .form-field {
      display: flex;
      flex-direction: column;
      gap: 8px;
      font-size: 13px;

      .provider-select {
        position: relative;
        display: block;
        min-width: 0;

        .input {
          width: 100%;
          min-width: 0;
          box-sizing: border-box;
          padding-right: 40px;
          appearance: none;
          text-overflow: ellipsis;
        }

        .provider-select-arrow {
          position: absolute;
          top: 50%;
          right: 12px;
          color: var(--color-text-muted);
          pointer-events: none;
          transform: translateY(-50%);
        }

        .input:disabled + .provider-select-arrow {
          color: var(--color-text-soft);
        }
      }
    }
    .form-grid {
      display: flex;
      flex-wrap: wrap;
      gap: 16px;

      .form-field {
        flex: 1 1 280px;
        min-width: 0;
      }

      .protocol-hint-row {
        display: flex;
        flex: 1 1 100%;
        align-items: center;
        flex-wrap: wrap;
        gap: 8px;
        margin-top: -6px;

        .protocol-endpoint-tag {
          display: inline-flex;
          align-items: center;
          padding: 2px 8px;
          border: 1px solid var(--color-info-line, var(--color-line));
          border-radius: 999px;
          background: var(--color-primary-soft);
          color: var(--color-primary);
          font-family: monospace;
          font-size: var(--font-size-xs);
          line-height: 18px;
        }

        .protocol-hint-text {
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
        }
      }
    }
    .check-field {
      display: inline-flex;
      align-items: center;
      gap: 8px;
      margin-right: 16px;
    }
    .provider-key-editor {
      display: flex;
      flex-direction: column;
      gap: 10px;

      .key-editor-header {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 10px;

        .key-editor-title {
          display: inline-flex;
          align-items: center;
          gap: 6px;
          min-width: 0;

          .key-editor-icon {
            flex: none;
            color: var(--color-primary);
          }

          .key-editor-label {
            color: var(--color-text);
            font-size: var(--font-size-sm);
          }

          .key-editor-count {
            display: inline-flex;
            align-items: center;
            padding: 1px 7px;
            border-radius: 999px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
          }
        }

        .key-add-button {
          min-height: 30px;
          padding: 0 10px;
          font-size: var(--font-size-xs);
        }
      }

      .key-edit-list {
        display: flex;
        flex-direction: column;
        gap: 10px;

        .key-edit-entry {
          display: flex;
          flex-direction: column;
          gap: 10px;
          padding: 12px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);
          transition:
            border-color 0.15s ease,
            background-color 0.15s ease;

          &.key-edit-entry-active {
            border-color: var(--color-primary);
            background: color-mix(
              in srgb,
              var(--color-primary-soft) 55%,
              var(--color-panel)
            );
          }

          .key-entry-header {
            display: flex;
            align-items: center;
            justify-content: space-between;
            flex-wrap: wrap;
            gap: 8px;

            .key-entry-meta {
              display: inline-flex;
              align-items: center;
              flex-wrap: wrap;
              gap: 7px;
              min-width: 0;

              .key-status-dot {
                width: 7px;
                height: 7px;
                flex: none;
                border-radius: 999px;
                background: var(--color-text-soft);

                &.key-status-dot-active {
                  background: var(--color-success);
                }

                &.key-status-dot-draft {
                  background: var(--color-warning);
                }

                &.key-status-dot-muted {
                  background: var(--color-text-soft);
                }
              }

              .key-entry-name {
                overflow: hidden;
                max-width: 220px;
                color: var(--color-text);
                font-size: var(--font-size-sm);
                text-overflow: ellipsis;
                white-space: nowrap;
              }

              .key-status-badge {
                display: inline-flex;
                align-items: center;
                padding: 1px 7px;
                border: 1px solid var(--color-line);
                border-radius: 999px;
                background: var(--color-panel-soft);
                color: var(--color-text-muted);
                font-size: 11px;
                line-height: 16px;

                &.key-status-badge-active {
                  border-color: var(--color-success-line);
                  background: var(--color-success-soft);
                  color: var(--color-success);
                }

                &.key-status-badge-draft {
                  border-color: var(--color-warning-line);
                  background: var(--color-warning-soft);
                  color: var(--color-warning);
                }

                &.key-status-badge-muted {
                  color: var(--color-text-soft);
                }
              }

              .key-model-badge {
                display: inline-flex;
                align-items: center;
                padding: 1px 7px;
                border-radius: 999px;
                background: var(--color-primary-soft);
                color: var(--color-primary);
                font-size: 11px;
                line-height: 16px;
              }
            }

            .key-entry-actions {
              display: inline-flex;
              align-items: center;
              gap: 6px;
              flex: none;

              .key-use-button {
                min-height: 28px;
                padding: 0 10px;
                border-color: var(--color-info-line, var(--color-line));
                background: var(--color-panel);
                color: var(--color-primary);
                font-size: var(--font-size-xs);

                &:hover:not(:disabled) {
                  border-color: var(--color-primary);
                  background: var(--color-primary-soft);
                }

                .key-spinning-icon {
                  animation: key-spin 0.9s linear infinite;
                }
              }

              .key-remove-button {
                min-height: 28px;
                padding: 0 9px;
                color: var(--color-danger);
                font-size: var(--font-size-xs);

                &:hover:not(:disabled) {
                  border-color: var(--color-danger-line);
                  background: var(--color-danger-soft);
                }
              }
            }
          }

          .key-edit-fields {
            display: grid;
            grid-template-columns: minmax(110px, 1fr) minmax(
                100px,
                0.9fr
              ) minmax(180px, 1.8fr);
            gap: 10px;

            .key-secret-field {
              .key-secret-control {
                position: relative;
                display: block;

                .key-secret-input {
                  width: 100%;
                  padding-right: 34px;
                  font-family: monospace;
                }

                .key-secret-toggle {
                  position: absolute;
                  top: 50%;
                  right: 6px;
                  display: inline-flex;
                  width: 24px;
                  height: 24px;
                  align-items: center;
                  justify-content: center;
                  padding: 0;
                  border: 0;
                  border-radius: 6px;
                  background: transparent;
                  color: var(--color-text-muted);
                  cursor: pointer;
                  transform: translateY(-50%);

                  &:hover {
                    background: var(--color-panel-soft);
                    color: var(--color-text);
                  }
                }
              }
            }
          }
        }
      }

      .key-editor-empty {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 14px;
        border: 1px dashed var(--color-line-strong);
        border-radius: 10px;
        background: var(--color-panel-soft);

        .key-empty-text {
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
        }
      }
    }
    .editor-model-section {
      display: flex;
      flex-direction: column;
      gap: 8px;

      .editor-inline-notice {
        display: inline-flex;
        align-items: center;
        gap: 6px;
        padding: 7px 10px;
        border: 1px solid var(--color-warning-line);
        border-radius: 8px;
        background: var(--color-warning-soft);
        color: var(--color-warning);
        font-size: var(--font-size-xs);

        .editor-notice-text {
          line-height: 1.4;
        }
      }
    }
    @media (max-width: 640px) {
      .provider-key-editor {
        .key-edit-list {
          .key-edit-entry {
            .key-edit-fields {
              grid-template-columns: 1fr;
            }
          }
        }
      }
    }
    .advanced-fields {
      padding: 14px;
      border: 1px solid var(--color-line);
      border-radius: 8px;

      .form-field,
      .form-grid,
      .muted {
        margin-top: 16px;
      }
    }
    .form-footer {
      position: sticky;
      bottom: 0;
      z-index: 1;
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 10px;
      padding: 12px 0;
      border-top: 1px solid var(--color-line);
      background: var(--color-panel);

      .form-footer-hint {
        color: var(--color-warning);
        font-size: var(--font-size-xs);
      }

      .form-footer-actions {
        display: inline-flex;
        align-items: center;
        gap: 10px;
        margin-left: auto;
      }
    }
    @keyframes key-spin {
      from {
        transform: rotate(0deg);
      }
      to {
        transform: rotate(360deg);
      }
    }
    .code-input {
      font-family: monospace;
      resize: vertical;
    }
    .muted {
      margin: 0;
    }
    .card-actions {
      display: flex;
      gap: 10px;
    }
  }
  .delete-modal-header {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }
  .delete-modal-icon {
    display: grid;
    width: 40px;
    height: 40px;
    flex: none;
    place-items: center;
    border: 1px solid rgba(220, 38, 38, 0.2);
    border-radius: 10px;
    background: rgba(220, 38, 38, 0.08);
    color: #dc2626;
  }
  .delete-modal-title-group {
    min-width: 0;

    h2 {
      margin: 0;
      font-size: var(--font-size-lg);
      line-height: 1.3;
    }

    p {
      margin: 3px 0 0;
      color: var(--color-text-muted);
      font-size: var(--font-size-sm);
    }
  }
  .delete-modal-body {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding-top: 8px;
  }
  .delete-target-card {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 14px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-surface, rgba(148, 163, 184, 0.06));
  }
  .delete-target-avatar {
    display: grid;
    width: 36px;
    height: 36px;
    flex: none;
    place-items: center;
    overflow: hidden;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text-muted);

    :deep(img) {
      width: 22px;
      height: 22px;
      object-fit: contain;
    }
  }
  .delete-target-info {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .delete-target-name {
    overflow: hidden;
    font-size: var(--font-size-base);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .delete-target-meta {
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs, 12px);
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .delete-modal-notes {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding-left: 18px;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    line-height: 1.5;
  }
  .delete-modal-footer {
    display: flex;
    justify-content: flex-end;
    gap: 10px;
    padding-top: 14px;
    border-top: 1px solid var(--color-line);
  }
  .delete-modal-close {
    display: grid;
    width: 32px;
    height: 32px;
    flex: none;
    place-items: center;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    cursor: pointer;
    font-size: var(--font-size-lg);
    line-height: 1;

    &:hover {
      color: var(--color-text);
    }
  }
}
@keyframes quota-loading {
  from {
    background-position: 200% 0;
  }
  to {
    background-position: -200% 0;
  }
}

@keyframes quota-refresh-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
