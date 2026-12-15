import assert from "node:assert/strict"
import { spawn } from "node:child_process"
import { randomUUID } from "node:crypto"
import { once } from "node:events"
import {
  cp,
  mkdtemp,
  readFile,
  realpath,
  rm,
  writeFile
} from "node:fs/promises"
import { createServer } from "node:http"
import { tmpdir } from "node:os"
import { dirname, join, resolve } from "node:path"
import { setTimeout as delay } from "node:timers/promises"
import { direct, directAddress } from "../extensions/simo/direct-protocol.js"

const profile = await mkdtemp(join(tmpdir(), "simo-direct-"))
const artifact = "artifacts/simo-direct"
const bridge = resolve(artifact, "simo-browser-control/scripts/simo.cjs")
const fixture = createServer((req, res) => {
  res.setHeader("content-type", "text/html")
  res.end(
    '<!doctype html><title>Direct fixture</title><main><input id="entry" aria-label="Example"><h1>SIMO fixture</h1></main>'
  )
})
let daemon
let browser

async function waitFor(read, message, timeout = 8000) {
  const end = Date.now() + timeout
  while (Date.now() < end) {
    const result = await read()
    if (result) return result
    await delay(50)
  }
  throw new Error(message)
}

const commandUrl = `http://${directAddress}${direct.path}/command`
const headers = {
  "content-type": "application/json",
  "x-simo-client": "simo-local-cli"
}
const call = async (method, params = {}) => {
  const response = await fetch(commandUrl, {
    method: "POST",
    headers,
    body: JSON.stringify({ method, params }),
    signal: AbortSignal.timeout(10_000)
  })
  return response.json()
}
const result = async (...args) => {
  const reply = await call(...args)
  assert.equal(reply.ok, true, JSON.stringify(reply))
  return reply.result
}

try {
  daemon = spawn(process.execPath, [bridge, "serve"], {
    stdio: ["ignore", "pipe", "inherit"],
    windowsHide: true
  })
  const [firstReply] = await once(daemon.stdout, "data")
  assert.equal(
    JSON.parse(firstReply).result?.listening,
    true,
    firstReply.toString()
  )
  const websiteCommand = await fetch(commandUrl, {
    method: "POST",
    headers: { ...headers, origin: "http://example.test" },
    body: JSON.stringify({ method: "instances.list", params: {} })
  })
  assert.equal(websiteCommand.status, 403)
  assert.deepEqual((await result("instances.list")).instances, [])

  await new Promise((done) => fixture.listen(0, "127.0.0.1", done))
  const origin = `http://127.0.0.1:${fixture.address().port}/`
  browser = spawn(
    process.env.CHROME_PATH ||
      "C:/Program Files/Google/Chrome/Application/chrome.exe",
    [
      "--headless=new",
      "--disable-gpu",
      "--disable-background-networking",
      "--no-first-run",
      "--no-default-browser-check",
      "--enable-unsafe-extension-debugging",
      "--remote-debugging-pipe",
      `--user-data-dir=${profile}`,
      origin
    ],
    { stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"], windowsHide: true }
  )

  const pending = new Map()
  let serial = 0
  let buffer = ""
  const cdp = (method, params = {}, sessionId) =>
    new Promise((resolve, reject) => {
      const id = ++serial
      pending.set(id, { resolve, reject })
      browser.stdio[3].write(
        JSON.stringify({ id, method, params, sessionId }) + "\0"
      )
    })
  browser.once("exit", () => {
    for (const { reject } of pending.values())
      reject(new Error("Chrome 已退出"))
    pending.clear()
  })
  browser.stdio[4].setEncoding("utf8").on("data", (chunk) => {
    buffer += chunk
    for (let end; (end = buffer.indexOf("\0")) !== -1; ) {
      const reply = JSON.parse(buffer.slice(0, end))
      buffer = buffer.slice(end + 1)
      const waiter = pending.get(reply.id)
      if (!waiter) continue
      pending.delete(reply.id)
      if (reply.error) waiter.reject(new Error(reply.error.message))
      else waiter.resolve(reply.result)
    }
  })
  let extensionPath = resolve(artifact, "simo")
  if (process.env.SIMO_TEST_WITHOUT_NATIVE === "1") {
    const standalone = join(profile, "standalone-extension")
    await cp(extensionPath, standalone, { recursive: true })
    const manifestPath = join(standalone, "manifest.json")
    const manifest = JSON.parse(await readFile(manifestPath, "utf8"))
    manifest.permissions = manifest.permissions.filter(
      (item) => item !== "nativeMessaging"
    )
    await writeFile(manifestPath, JSON.stringify(manifest))
    extensionPath = standalone
  }
  const { id: extensionId } = await cdp("Extensions.loadUnpacked", {
    path: extensionPath
  })
  assert.equal(extensionId, direct.extensionId)
  const { instanceId } = await result("instances.wait", { timeoutMs: 7000 })
  const client = { clientId: randomUUID(), instanceId }
  assert.equal((await result("session.status", client)).state, "standby")
  assert.equal(
    (await result("tools.list", client)).tools.find(
      (tool) => tool.name === "inspect_page"
    ).available,
    false
  )

  const targets = async () => (await cdp("Target.getTargets")).targetInfos
  const page = await waitFor(
    async () => (await targets()).find(({ url }) => url === origin),
    "网页尚未打开"
  )
  const worker = await waitFor(
    async () =>
      (await targets()).find(
        ({ url }) => url === `chrome-extension://${extensionId}/worker.js`
      ),
    "扩展后台尚未启动"
  )
  const attach = async ({ targetId }) =>
    (await cdp("Target.attachToTarget", { targetId, flatten: true })).sessionId
  const [pageSession, workerSession] = await Promise.all([
    attach(page),
    attach(worker)
  ])
  const evaluate = async (sessionId, expression) => {
    const reply = await cdp(
      "Runtime.evaluate",
      { expression, awaitPromise: true, returnByValue: true },
      sessionId
    )
    if (reply.exceptionDetails)
      throw new Error(
        reply.exceptionDetails.exception?.description ||
          reply.exceptionDetails.text
      )
    return reply.result.value
  }
  const inPage = (expression) => evaluate(pageSession, expression)
  const inWorker = (expression) => evaluate(workerSession, expression)
  const tabId = await inWorker(
    "chrome.tabs.query({active:true,currentWindow:true}).then(([tab]) => tab.id)"
  )
  const { targetInfos: tabs } = await cdp("Target.getTargets", {
    filter: [{ type: "tab" }]
  })
  const tabTarget = tabs.find(({ url }) => url === origin)
  assert.ok(tabTarget)
  const openPanel = () =>
    cdp("Extensions.triggerAction", {
      id: extensionId,
      targetId: tabTarget.targetId
    })
  await openPanel()
  const panels =
    'chrome.runtime.getContexts({contextTypes:["SIDE_PANEL"]}).then(items => items.length)'
  await waitFor(() => inWorker(panels), "SIMO 侧栏未能打开")

  const { takeoverId, target } = await result("takeover.start", client)
  const task = { ...client, takeoverId }
  const tool = (name, args = {}, requestId = randomUUID()) =>
    result("tools.call", { ...task, requestId, tool: name, args })
  assert.equal(await inWorker(panels), 0)
  await openPanel()
  assert.equal(
    await inWorker(
      `chrome.sidePanel.getOptions({tabId:${tabId}}).then(options => options.enabled)`
    ),
    false
  )
  assert.equal(await inWorker(panels), 0)
  assert.equal(
    (await call("takeover.start", { ...client, clientId: randomUUID() })).error
      .code,
    "TAKEOVER_BUSY"
  )
  const snapshot = await tool("inspect_page", { tabId: target.tabId })
  assert.equal(snapshot.title, "Direct fixture")
  const entry = snapshot.elements.find(({ name }) => name === "Example")
  assert.ok(entry, JSON.stringify(snapshot.elements))
  const requestId = randomUUID()
  const args = { target: { ref: entry.ref }, text: "Approved once" }
  const fill = tool("fill_element", args, requestId)
  await waitFor(
    async () =>
      (await result("events.read", client)).events.some(
        ({ method }) => method === "approval.required"
      ),
    "未收到批准事件"
  )
  assert.equal(await inPage('document.querySelector("#entry").value'), "")

  // CDP 提供可信点击，网页脚本无法访问封闭的 Shadow DOM。
  const { root } = await cdp(
    "DOM.getDocument",
    { depth: -1, pierce: true },
    pageSession
  )
  function findApproval(node) {
    if (
      node.localName === "button" &&
      node.children?.some(({ nodeValue }) => nodeValue === "批准")
    )
      return node
    for (const item of [
      ...(node.children ?? []),
      ...(node.shadowRoots ?? [])
    ]) {
      const found = findApproval(item)
      if (found) return found
    }
  }
  const approval = findApproval(root)
  assert.ok(approval, "接管悬浮框缺少批准按钮")
  const { model } = await cdp(
    "DOM.getBoxModel",
    { nodeId: approval.nodeId },
    pageSession
  )
  const x = (model.content[0] + model.content[4]) / 2
  const y = (model.content[1] + model.content[5]) / 2
  for (const type of ["mousePressed", "mouseReleased"])
    await cdp(
      "Input.dispatchMouseEvent",
      { type, x, y, button: "left", clickCount: 1 },
      pageSession
    )
  const filled = await fill
  assert.equal(filled.actionReceipt.state, "settled", JSON.stringify(filled))
  assert.equal(
    await inPage('document.querySelector("#entry").value'),
    "Approved once"
  )
  assert.deepEqual(await tool("fill_element", args, requestId), filled)
  assert.equal(
    (
      await call("tools.call", {
        ...task,
        requestId: randomUUID(),
        tool: "execute_page_script",
        args: {}
      })
    ).error.code,
    "TOOL_UNAVAILABLE"
  )

  await result("takeover.release", task)
  assert.equal(
    await inPage('Boolean(document.querySelector("[data-simo-control]"))'),
    false
  )
  await openPanel()
  await waitFor(() => inWorker(panels), "释放后侧栏未恢复")

  const second = await result("takeover.start", client)
  const repeat = await result("tools.call", {
    ...client,
    takeoverId: second.takeoverId,
    tool: "fill_element",
    requestId,
    args
  })
  assert.equal(repeat.code, "ALREADY_DISPATCHED")
  assert.equal(repeat.actionReceipt.id, filled.actionReceipt.id)

  await cdp("Page.navigate", { url: `${origin}new-document` }, pageSession)
  await waitFor(
    async () => (await result("session.status", client)).state === "standby",
    "文档切换未结束旧接管"
  )
  assert.equal(
    (
      await call("tools.call", {
        ...client,
        takeoverId: second.takeoverId,
        tool: "inspect_page",
        requestId: randomUUID(),
        args: {}
      })
    ).error.code,
    "TAKEOVER_EXPIRED"
  )
  await waitFor(
    () => inPage('document.readyState === "complete"'),
    "新文档尚未加载"
  )
  await result("takeover.start", client)
  const exit = once(daemon, "exit")
  daemon.kill()
  await exit
  await waitFor(
    () => inPage('!document.querySelector("[data-simo-control]")'),
    "失联后提示未清理"
  )
  await waitFor(
    () =>
      inWorker(
        `chrome.sidePanel.getOptions({tabId:${tabId}}).then(options => options.enabled)`
      ),
    "失联后侧栏设置未恢复"
  )
  console.log(
    "SIMO Chrome 验证通过：自动直连、侧栏关闭、工具读取与审批、请求去重、释放及断线恢复"
  )
  await cdp("Browser.close")
} finally {
  for (const child of [browser, daemon]) {
    if (child?.pid && child.exitCode === null && child.signalCode === null) {
      const exit = once(child, "exit")
      if (child.kill()) await exit
    }
  }
  fixture.closeAllConnections()
  await new Promise((done) => fixture.close(done))
  const resolved = await realpath(profile)
  assert.equal(
    dirname(resolved).toLowerCase(),
    (await realpath(tmpdir())).toLowerCase()
  )
  await rm(resolved, {
    recursive: true,
    force: true,
    maxRetries: 10,
    retryDelay: 200
  })
}
