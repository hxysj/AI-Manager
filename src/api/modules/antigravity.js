import { serviceProviderApi } from "./service-providers"

export const antigravityApi = {
  cliInfo: () => serviceProviderApi.invoke("antigravity-cli-info"),
  cliCheck: (path) =>
    serviceProviderApi.invoke(
      "antigravity-cli-check",
      path !== undefined ? { path } : undefined
    ),
  cliInstallStart: () =>
    serviceProviderApi.invoke("antigravity-cli-install-start"),
  cliInstallStatus: (taskId) =>
    serviceProviderApi.invoke(
      "antigravity-cli-install-status",
      taskId ? { taskId } : undefined
    ),
  cliInstallCancel: (taskId) =>
    serviceProviderApi.invoke(
      "antigravity-cli-install-cancel",
      taskId ? { taskId } : undefined
    ),
  login: (payload) => serviceProviderApi.invoke("google-login", payload),
  loginState: (flowId) =>
    serviceProviderApi.invoke(
      "google-login-state",
      flowId ? { flowId } : undefined
    ),
  loginSubmit: (flowId, input) =>
    serviceProviderApi.invoke("google-login-submit", { flowId, input }),
  cancelLogin: (flowId) =>
    serviceProviderApi.invoke(
      "google-cancel-login",
      flowId ? { flowId } : undefined
    ),
  authStatus: (providerId) =>
    serviceProviderApi.invoke("google-auth-status", { providerId }),
  localInfo: () => serviceProviderApi.invoke("antigravity-local-info"),
  importLocal: (payload) =>
    serviceProviderApi.invoke("antigravity-import-local", payload),
  openClient: (clientId, providerId) =>
    serviceProviderApi.invoke("antigravity-open", { clientId, providerId }),
  applyAccount: (clientId, providerId) =>
    serviceProviderApi.invoke("antigravity-apply", { clientId, providerId })
}
