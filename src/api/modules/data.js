import { request, subscribeReady } from "../request"

export const dataApi = {
  exportDataBackup: () => request("data:export"),
  previewDataBackupRestore: () => request("data:preview-restore"),
  restoreDataBackup: (payload) => request("data:restore", payload),
  listLocalBackups: () => request("data:local-backups"),
  createLocalBackup: () => request("data:local-backup-now"),
  previewLocalBackupRestore: (payload) =>
    request("data:local-backup-preview", payload),
  restoreLocalBackup: (payload) =>
    request("data:local-backup-restore", payload),
  pushCloudBackup: (payload) => request("data:cloud-push", payload),
  inspectCloudBackup: (payload) => request("data:cloud-inspect", payload),
  previewCloudBackupRestore: (payload) =>
    request("data:cloud-preview", payload),
  // 先注册监听，再开始预览，确保能收到首个阶段。
  onCloudPreviewProgress: (callback) =>
    subscribeReady("data:cloud-preview-progress", callback),
  cancelCloudBackupPreview: (previewId) =>
    request("data:cloud-preview-cancel", { previewId }),
  pullCloudBackup: (payload) => request("data:cloud-pull", payload)
}
