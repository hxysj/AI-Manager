import { createTool } from "@mastra/core/tools"
import config from "./config.mjs"
import settings from "./settings.mjs"
import windows from "./windows.mjs"
import pet from "./pet.mjs"
import jsonEditor from "./json-editor.mjs"
import skills from "./skills.mjs"
import ui from "./ui.mjs"
import appApi, { moduleTools } from "./app-api.mjs"
import catalog from "./catalog.json" with { type: "json" }
import { z } from "zod"
export { catalog }

// 注册、管理目录和模型可见工具使用同一组稳定 ID。
export function createTools(signal, nativeTool, disabled = [], workspaceMode = false) {
  return Object.fromEntries(
    [
      ...config,
      ...settings,
      ...windows,
      ...pet,
      ...jsonEditor,
      ...skills,
      {
        id: "assistant_workspace_files",
        description:
          "操作应用工作区。list 浏览目录，read 按行读取 UTF-8 文本，mkdir 新建一级目录，create 新建文件，replace 修改文件，move 移动或重命名文件及目录，delete 移除文件及目录。路径相对于工作区。" +
          (workspaceMode ? " git-status 查询当前工作区根目录的 Git 状态，git-pull 快进拉取当前分支的上游。这两个操作不传路径。" : ""),
        inputSchema: z
          .object({
            operation: z.enum([
              "list",
              "read",
              "create",
              "mkdir",
              "replace",
              "move",
              "delete",
              ...(workspaceMode ? ["git-status", "git-pull"] : [])
            ]),
            path: z.string().max(1024).optional(),
            offset: z.number().int().min(0).optional(),
            startLine: z.number().int().min(1).optional(),
            lines: z.number().int().min(1).max(50).optional(),
            destination: z.string().max(1024).optional(),
            content: z.string().max(65536).optional()
          })
          .strict()
      },
      ...ui,
      ...appApi,
      ...moduleTools
    ]
      .filter(
        (definition) =>
          !disabled.includes(definition.id) &&
          !(
            definition.id.startsWith("app_") &&
            disabled.includes("call_app_api")
          )
      )
      .map((definition) => [
        definition.id,
        createTool({
          ...definition,
          execute: async (args) => {
            if (definition.execute)
              return definition.execute(args, nativeTool, signal)
            if (definition.id === "write_json_editor") JSON.parse(args.result)
            return nativeTool(definition.id, args, signal)
          }
        })
      ])
  )
}
