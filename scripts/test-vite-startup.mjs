import assert from "node:assert/strict"
import { mkdtemp, readFile, rm } from "node:fs/promises"
import { tmpdir } from "node:os"
import { join, resolve, dirname } from "node:path"
import { createServer, loadConfigFromFile } from "vite"

const configFile = resolve("vite.config.js")
const loaded = await loadConfigFromFile(
  { command: "serve", mode: "development" },
  configFile
)
const plugin = loaded.config.plugins.find((item) => item.name === "vite:vue")
const updates = []

// 尚未触发 buildStart 时，普通文件和 Vue 文件变更都不能中断热更新。
for (const file of [
  "src/main.js",
  "src/features/tools/browser-guide/index.vue"
]) {
  await plugin.handleHotUpdate({
    file: resolve(file),
    modules: [],
    read: () => readFile(file, "utf8"),
    server: { ws: { send: (event) => updates.push(event) } }
  })
}
assert.equal(updates.length, 2)
assert.notEqual(loaded.config.server.hmr?.overlay, false)

const directory = await mkdtemp(join(tmpdir(), "ai-manager-vite-startup-"))
let server
try {
  // 测试与运行中的桌面应用使用不同缓存，避免重建依赖时互相覆盖。
  server = await createServer({
    configFile,
    cacheDir: join(directory, "vite-cache"),
    server: { host: "127.0.0.1", port: 0, strictPort: false, watch: null },
    logLevel: "error"
  })
  await server.listen()
  const base = `http://127.0.0.1:${server.httpServer.address().port}`
  const entry = await fetch(`${base}/src/main.js`)
  assert.equal(entry.status, 200)
  const source = await entry.text()
  const modules = [...source.matchAll(/["']([^"']*\/deps\/[^"']+)["']/g)].map(
    (match) => match[1]
  )
  assert.ok(modules.some((url) => url.includes("/vue.js?")))
  assert.ok(modules.some((url) => url.includes("/element-plus.js?")))
  for (const url of new Set(modules)) {
    const response = await fetch(new URL(url, base))
    assert.equal(response.status, 200, `启动依赖加载失败：${url}`)
  }
  console.log(
    "Vite 启动验证通过：编译器初始化前热更新、独立测试缓存、启动依赖加载，错误遮罩保持开启"
  )
} finally {
  await server?.close()
  assert.equal(dirname(directory), tmpdir())
  await rm(directory, { recursive: true, force: true })
}
