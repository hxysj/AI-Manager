import { request, subscribe, subscribeReady } from "../request"

export const pluginApi = {
  badges: () => request("plugins:badges"),
  onBadges: (callback) => subscribeReady("plugins:badges", callback),
  list: () => request("plugins:list"),
  saveConfig: (payload) => request("plugins:save-config", payload),
  catalog: (payload) => request("plugins:catalog", payload),
  installLocal: (payload) => request("plugins:install-local", payload),
  installZip: (payload) => request("plugins:install-zip", payload),
  installRemote: (payload) => request("plugins:install-remote", payload),
  downloadStates: () => request("plugins:download-states"),
  pauseDownload: (payload) => request("plugins:pause-download", payload),
  cancelDownload: (payload) => request("plugins:cancel-download", payload),
  setEnabled: (payload) => request("plugins:set-enabled", payload),
  setBackupPermission: (payload) =>
    request("plugins:set-backup-permission", payload),
  setDevUrl: (payload) => request("plugins:set-dev-url", payload),
  uninstall: (payload) => request("plugins:uninstall", payload),
  storageGet: (payload) => request("plugins:storage-get", payload),
  storageSet: (payload) => request("plugins:storage-set", payload),
  storageDelete: (payload) => request("plugins:storage-delete", payload),
  backendCall: (payload) => request("plugins:backend-call", payload),
  backendStop: (payload) => request("plugins:backend-stop", payload),
  onChanged: (callback) => subscribe("plugins:changed", callback),
  onBackendEvent: (callback) =>
    subscribeReady("plugins:backend-event", callback),
  onDownloadProgress: (callback) =>
    subscribeReady("plugins:download-progress", callback)
}
