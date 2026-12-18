import { request } from "../request"

export const toolboxApi = {
  // 插件 AI 请求由后端注入当前 Codex Provider 的密钥和地址。
  requestPluginAi: (payload) => request("tools:ai-request", payload)
}
