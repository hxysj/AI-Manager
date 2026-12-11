import { build } from "esbuild"

// 扩展与桌面端共用 Markdown 解析器。产物随扩展打包，无需联网加载脚本。
await build({
  stdin: {
    contents: `
      import { micromark } from "micromark"
      import { gfm, gfmHtml } from "micromark-extension-gfm"
      export { reasoningEffortLabels } from "./src/constants/reasoning-efforts.js"
      export { assistantModelGroups, assistantModelSwitch } from "./src/features/assistant/model-options.js"
      const options = { extensions: [gfm()], htmlExtensions: [gfmHtml()] }
      export const renderMarkdown = text => micromark(text, options)
    `,
    resolveDir: process.cwd()
  },
  outfile: "extensions/simo/markdown.js",
  bundle: true,
  platform: "browser",
  format: "esm",
  target: "chrome116",
  minify: true,
  legalComments: "eof"
})

// 构建智枢网页内容脚本，保留适配器的 MIT 许可。
await build({
  entryPoints: [
    "chatgpt",
    "claude",
    "gemini",
    "grok",
    "deepseek",
    "doubao",
    "kimi",
    "qianwen"
  ].map((name) => `extensions/zhishu/adapter-source/src/content/${name}.ts`),
  outdir: "extensions/zhishu/zhishu-adapters",
  bundle: true,
  platform: "browser",
  format: "iife",
  target: "chrome116",
  legalComments: "eof"
})
