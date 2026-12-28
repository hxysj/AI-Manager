import { z } from "zod"

// 按能力集中维护工具定义，执行通过原生回调读取真实应用状态。
export default [
  {
    id: "set_pet_action",
    description:
      "指定桌宠动作或恢复自动播放；message 可更新桌宠气泡。支持 auto、24 套常用动作以及当前桌宠 pet.json 中声明的自定义动作，仅使用用户要求的动作。",
    inputSchema: z.object({
      action: z.string().regex(/^[A-Za-z0-9_-]{1,64}$/),
      message: z.string().max(160).optional()
    })
  }
]
