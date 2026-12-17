import { request } from "../request"

export const toolboxApi = {
  // 提示词库分页读取，完整提示词只在打开详情时加载。
  imagePromptCatalog: () => request("tools:image-prompts-catalog"),
  listImagePrompts: (payload) => request("tools:image-prompts-list", payload),
  imagePromptDetail: (payload) =>
    request("tools:image-prompts-detail", payload),
  importImagePrompts: (payload) =>
    request("tools:image-prompts-import", payload),
  // 图片生成只由后端读取官方账号凭据，前端只传账号 ID。
  imageAccounts: () => request("tools:image-accounts"),
  // 模型目录使用匿名会话，后端只读取所选账号的代理配置。
  imageModels: (payload) => request("tools:image-models", payload),
  // Web 生图额度由后端使用所选账号查询，凭据不进入前端。
  imageQuota: (payload) => request("tools:image-quota", payload),
  submitImageTask: (payload) => request("tools:image-submit", payload),
  submitImageBatch: (payload) => request("tools:image-submit-batch", payload),
  // 批次等待在后端挂起，任务结束后一次返回，不由前端定时查询。
  waitImageTasks: (payload) => request("tools:image-wait", payload),
  imageTaskPreviews: (payload) => request("tools:image-previews", payload),
  imageHistory: () => request("tools:image-history"),
  imageWebConversations: () => request("tools:image-web-conversations"),
  deleteImageWebConversations: (payload) =>
    request("tools:image-web-conversations-delete", payload),
  resumeImageTask: (payload) => request("tools:image-resume", payload),
  cancelImageTasks: (payload) => request("tools:image-cancel", payload),
  listImageTasks: (payload) => request("tools:image-list", payload),
  imageTaskDetail: (payload) => request("tools:image-detail", payload),
  imageTaskInputs: (payload) => request("tools:image-inputs", payload),
  clearImageResults: (payload) => request("tools:image-clear-results", payload),
  deleteImageTasks: (payload) => request("tools:image-delete", payload),
  exportImageTasks: (payload) => request("tools:image-export", payload),
  exportImageTaskBundle: (payload) =>
    request("tools:image-task-export", payload),
  importImageTaskBundle: (payload) =>
    request("tools:image-task-import", payload),
  pushImageTaskBundleToKoofr: (payload) =>
    request("tools:image-task-cloud-push", payload),
  pullImageTaskBundleFromKoofr: (payload) =>
    request("tools:image-task-cloud-pull", payload),
  // 插件 AI 请求由后端注入当前 Codex Provider 的密钥和地址。
  requestPluginAi: (payload) => request("tools:ai-request", payload),
}
