import { request, subscribeReady } from "../request"

// 助手任务由后台持有，窗口关闭后仍可通过快照恢复进度。
export const assistantApi = {
  bootstrap: () => request("assistant:bootstrap"),
  catalog: () => request("assistant:catalog"),
  registerModel: (targetId, model) =>
    request("assistant:register-model", { targetId, model }),
  reasoningOptions: (targetId, model) =>
    request("assistant:reasoning-options", { targetId, model }),
  importSkill: (path) => request("assistant:skill-import", { path }),
  saveSkill: (skill) => request("assistant:skill-save", skill),
  readSkill: (id) => request("assistant:skill-read", { id }),
  skillFolder: (id) => request("assistant:skill-folder", { id }),
  getState: () => request("assistant:state"),
  listThreads: (page, workspaceId) =>
    request("assistant:threads", { page, workspaceId }),
  createThread: () => request("assistant:create-thread"),
  messages: (threadId, page = 0) =>
    request("assistant:messages", { threadId, page }),
  deleteThread: (threadId) => request("assistant:delete-thread", { threadId }),
  workspaceCatalog: () => request("assistant:workspace-catalog"),
  addWorkspace: (payload) => request("assistant:workspace-add", payload),
  editWorkspace: (payload) => request("assistant:workspace-edit", payload),
  selectWorkspace: (id) => request("assistant:workspace-select", { id }),
  removeWorkspace: (id) => request("assistant:workspace-remove", { id }),
  moveWorkspace: (id, category) =>
    request("assistant:workspace-recategorize", { id, category }),
  changeWorkspaceCategory: (action, payload) =>
    request(`assistant:workspace-category-${action}`, payload),
  changeWorkspaceEntry: (payload) =>
    request("assistant:workspace-entry", payload),
  workspaceFiles: (path = "", offset = 0, workspaceId) =>
    request("assistant:workspace-list", { path, offset, workspaceId }),
  workspacePreview: (path, workspaceId) =>
    request("assistant:workspace-preview", { path, workspaceId }),
  rewriteWorkspaceSelection: (payload) =>
    request("assistant:workspace-rewrite", payload),
  askWorkspaceSelection: (payload) =>
    request("assistant:workspace-ask", payload),
  replaceWorkspaceSelection: (payload) =>
    request("assistant:workspace-replace-selection", payload),
  attachWorkspaceFiles: (paths, workspaceId) =>
    request("assistant:workspace-attach", { paths, workspaceId }),
  send: (payload) => request("assistant:send", payload),
  context: (threadId) => request("assistant:context", { threadId }),
  compress: (threadId) => request("assistant:compress", { threadId }),
  publicMemory: () => request("assistant:public-memory"),
  savePublicMemory: (text, previous) =>
    request("assistant:save-public-memory", { text, previous }),
  desktopSend: (message, images = []) =>
    request("assistant:desktop-send", { message, images }),
  desktopOpen: () => request("assistant:desktop-open"),
  desktopReady: () => request("assistant:desktop-ready"),
  desktopResize: (height, menuOpen) =>
    request("assistant:desktop-resize", { height, menuOpen }),
  desktopClose: () => request("assistant:desktop-close"),
  desktopDrag: () => request("assistant:desktop-drag"),
  desktopStatus: () => request("assistant:desktop-status"),
  onDesktopOpen: (callback) =>
    subscribeReady("assistant:desktop-open", callback),
  onDesktopStatus: (callback) =>
    subscribeReady("assistant:desktop-status", callback),
  cancel: (runId) => request("assistant:cancel", { runId }),
  onEvent: (callback) => subscribeReady("assistant:event", callback),
  uiPending: (windowLabel) => request("assistant:ui-pending", { windowLabel }),
  uiClaim: (payload) => request("assistant:ui-claim", payload),
  uiResult: (payload) => request("assistant:ui-result", payload),
  onUiRequest: (callback) => subscribeReady("assistant:ui-request", callback),
  editorPending: () => request("assistant:editor-pending"),
  editorClaim: (payload) => request("assistant:editor-claim", payload),
  editorResult: (payload) => request("assistant:editor-result", payload),
  onEditorRequest: (callback) =>
    subscribeReady("assistant:editor-request", callback)
}
