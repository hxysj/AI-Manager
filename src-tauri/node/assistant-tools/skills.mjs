import { z } from "zod"
// 软件技能只读；助手技能是独立配置，正文按需加载。
export default [
  {
    id: "read_software_skills",
    description:
      "列出软件 Skills，包括软件中停用的 Skill。提供 id 或 skillName 可读取 SKILL.md，也可用 listFiles 和相对 path 浏览目录或读取引用文件。",
    inputSchema: z.object({
      id: z.string().max(200).optional(),
      skillName: z.string().max(200).optional(),
      path: z.string().max(1024).optional(),
      listFiles: z.boolean().optional(),
      offset: z.number().int().min(0).optional(),
      limit: z.number().int().min(1).max(24000).optional()
    })
  },
  {
    id: "read_assistant_skills",
    description:
      "列出助手和内置 Skill。提供 id 可读取 SKILL.md，也可用 listFiles 和相对 path 浏览目录或读取引用文件。",
    inputSchema: z.object({
      id: z.string().max(200).optional(),
      path: z.string().max(1024).optional(),
      listFiles: z.boolean().optional(),
      offset: z.number().int().min(0).optional(),
      limit: z.number().int().min(1).max(24000).optional()
    })
  }
]
