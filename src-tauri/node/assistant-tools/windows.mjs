import { z } from "zod"

// 按能力集中维护工具定义，执行通过原生回调读取真实应用状态。
export default [
  {
    id: "open_app_window",
    description:
      "显示并聚焦主面板或指定工具，返回 windowLabel 供界面工具使用。首次创建的窗口会在页面就绪后显示，可用 read_app_ui 回读。NOVA 在独立窗口打开，操作其他工具时对话仍保留。可用 toolId 包括 main、assistant、quick-notes、multi-protocol-gateway，以及 read_app_plugins 返回的已启用插件 id（插件未启用或不存在会失败）。",
    inputSchema: z.object({
      // 插件已迁出为动态能力，toolId 允许已启用插件的 ID；后端按 enabled_name 校验有效性。
      toolId: z
        .string()
        .trim()
        .min(1)
        .max(64)
        .regex(/^[a-z0-9][a-z0-9-]*$/, "工具 ID 只能包含小写字母、数字和连字符")
    })
  }
]
