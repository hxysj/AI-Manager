import { request, subscribe } from "../request"

export const workbuddyApi = {
  detect: () => request("workbuddy:detect"),
  clients: () => request("workbuddy:clients"),
  switchStatus: () => request("workbuddy:switch-status"),
  listInstances: () => request("workbuddy:list-instances"),
  saveInstance: (payload) => request("workbuddy:save-instance", payload),
  deleteInstance: (instanceId) =>
    request("workbuddy:delete-instance", { instanceId }),
  openClient: (domain, instanceId = "") =>
    request("workbuddy:open-client", {
      domain,
      ...(instanceId ? { instanceId } : {})
    }),
  switchAccount: (payload) => request("workbuddy:switch-account", payload),
  getConfig: () => request("workbuddy:get-config"),
  saveConfig: (config) => request("workbuddy:save-config", config),

  listAccounts: (domain = "") =>
    request("workbuddy:list-accounts", domain ? { domain } : {}),
  getAccount: (accountId) => request("workbuddy:get-account", { accountId }),
  deleteAccount: (accountId) =>
    request("workbuddy:delete-account", { accountId }),
  updateTags: (accountId, tags) =>
    request("workbuddy:update-tags", { accountId, tags }),

  startOAuth: (domain, targetAccountId = "") =>
    request("workbuddy:start-oauth", {
      domain,
      ...(targetAccountId ? { targetAccountId } : {})
    }),
  oauthStatus: (loginId) => request("workbuddy:oauth-status", { loginId }),
  cancelOAuth: (loginId) => request("workbuddy:cancel-oauth", { loginId }),

  importLocal: (domain, path = "") =>
    request("workbuddy:import-local", { domain, ...(path ? { path } : {}) }),
  importToken: (domain, token, refreshToken = "") =>
    request("workbuddy:import-token", {
      domain,
      token,
      ...(refreshToken ? { refreshToken } : {})
    }),

  refreshToken: (accountId) =>
    request("workbuddy:refresh-token", { accountId }),
  refreshQuota: (accountId) =>
    request("workbuddy:refresh-quota", { accountId }),
  refreshAllQuotas: (domain = "") =>
    request("workbuddy:refresh-all-quotas", domain ? { domain } : {}),

  cloudModels: (accountId) => request("workbuddy:cloud-models", { accountId }),
  modelRateLimits: (accountId, models) =>
    request("workbuddy:model-rate-limits", { accountId, models }),
  requestUsage: (payload) => request("workbuddy:request-usage", payload),
  acpModels: (accountId) => request("workbuddy:acp-models", { accountId }),

  checkinStatus: (accountId) =>
    request("workbuddy:checkin-status", { accountId }),
  checkin: (accountId) => request("workbuddy:checkin", { accountId }),
  checkinAll: (domain = "") =>
    request("workbuddy:checkin-all", domain ? { domain } : {}),

  accountCheckinOverview: (accountId) =>
    request("workbuddy:account-checkin-overview", { accountId }),
  saveAccountCheckin: (payload) =>
    request("workbuddy:save-account-checkin", payload),

  checkinOverview: (platform) =>
    request("workbuddy:checkin-overview", { platform }),
  saveCheckinConfig: (payload) =>
    request("workbuddy:save-checkin-config", payload),
  checkinLogs: (platform = "", limit = 100) =>
    request("workbuddy:checkin-logs", {
      ...(platform ? { platform } : {}),
      limit
    }),

  onAccountsChanged: (callback) =>
    subscribe("workbuddy:accounts-changed", callback),
  onOAuthUpdate: (callback) => subscribe("workbuddy:oauth-update", callback),
  onCheckinScheduleUpdated: (callback) =>
    subscribe("workbuddy:checkin-schedule-updated", callback)
}
