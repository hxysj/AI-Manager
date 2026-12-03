import { spawn } from "node:child_process"
import { once } from "node:events"
import { createHash } from "node:crypto"
import { readFile } from "node:fs/promises"
import { join } from "node:path"

const [executable, profile, directory, mode] = process.argv.slice(2)
const manifest = JSON.parse(
  await readFile(join(directory, "manifest.json"), "utf8")
)
const extensionId = [
  ...createHash("sha256")
    .update(Buffer.from(manifest.key, "base64"))
    .digest("hex")
    .slice(0, 32)
]
  .map((character) => "abcdefghijklmnop"[Number.parseInt(character, 16)])
  .join("")

// Chrome 的扩展安装接口要求独立用户目录与本地调试管道。
const chrome = spawn(
  executable,
  [
    `--user-data-dir=${profile}`,
    "--remote-debugging-pipe",
    "--enable-unsafe-extension-debugging",
    "--no-first-run",
    "--no-default-browser-check",
    ...(mode === "--headless" ? ["--headless"] : []),
    "chrome://extensions/"
  ],
  { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"], windowsHide: false }
)

const requests = new Map()
let nextId = 0
let buffer = ""
const [commands, replies] = chrome.stdio.slice(3)
const rejectPending = (error) => {
  for (const request of requests.values()) request.reject(error)
  requests.clear()
}
const exited = once(chrome, "exit")
exited.catch(rejectPending)
chrome.once("exit", () =>
  rejectPending(new Error("专用 Chrome 已关闭。若窗口已经打开，请关闭后再试。"))
)
commands.on("error", rejectPending)
replies.on("error", rejectPending)
replies.setEncoding("utf8")
replies.on("data", (chunk) => {
  buffer += chunk
  let end
  while ((end = buffer.indexOf("\0")) !== -1) {
    const frame = buffer.slice(0, end)
    buffer = buffer.slice(end + 1)
    const reply = JSON.parse(frame)
    const request = requests.get(reply.id)
    if (!request) continue
    requests.delete(reply.id)
    if (reply.error) request.reject(new Error(reply.error.message))
    else request.resolve(reply.result)
  }
})

function call(method, params = {}) {
  const id = ++nextId
  return new Promise((resolve, reject) => {
    requests.set(id, { resolve, reject })
    commands.write(`${JSON.stringify({ id, method, params })}\0`)
  })
}

const timer = setTimeout(
  () => rejectPending(new Error("等待 Chrome 确认安装超时")),
  15_000
)
try {
  await call("Browser.getVersion")
  const result = await call("Extensions.loadUnpacked", { path: directory })
  const { extensions } = await call("Extensions.getExtensions")
  if (
    result.id !== extensionId ||
    !extensions.some((item) => item.id === extensionId && item.enabled)
  )
    throw new Error("Chrome 未启用网页向导扩展")
  clearTimeout(timer)
  console.log(JSON.stringify({ installed: true, id: extensionId }))
  // 浏览器打开期间保持调试管道；安装完成后不再发送操作命令。
  if (mode === "--headless") await call("Browser.close")
  await exited
} catch (error) {
  clearTimeout(timer)
  console.log(JSON.stringify({ error: error.message }))
  if (chrome.exitCode === null) chrome.kill()
  process.exitCode = 1
}
