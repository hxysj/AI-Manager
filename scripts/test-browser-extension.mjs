import assert from "node:assert/strict"
import { spawn } from "node:child_process"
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

const profile = await mkdtemp(join(tmpdir(), "simo-browser-"))
const pending = new Map()
const executable =
  process.env.CHROME_PATH ||
  "C:/Program Files/Google/Chrome/Application/chrome.exe"
let browser
let serial = 0
let sentRequests = 0
const server = createServer((req, res) => {
  if (req.url === "/sample-download.txt") {
    res.writeHead(200, {
      "content-type": "text/plain; charset=utf-8",
      "content-disposition": 'attachment; filename="sample-download.txt"'
    })
    res.end("SIMO 下载测试")
    return
  }
  if (req.url === "/capture-viewport") {
    res.setHeader("content-type", "text/html; charset=utf-8")
    res.end(
      "<!doctype html><title>Capture viewport</title><style>html{background:#31ac57}</style>"
    )
    return
  }
  if (req.url?.startsWith("/submit?")) {
    sentRequests++
    res.writeHead(201, {
      "content-type": "application/json",
      "set-cookie": "session=private-cookie",
      "x-trace-id": "test-trace"
    })
    res.end(
      JSON.stringify({
        status: "saved",
        token: "private-token",
        count: sentRequests
      })
    )
    return
  }
  if (req.url === "/frame") {
    res.setHeader("content-type", "text/html")
    res.end('<button id="nested">Frame button</button>')
    return
  }
  res.setHeader("content-type", "text/html; charset=utf-8")
  res.end(`<!doctype html><title>SIMO fixture</title>
    <main id="container">
      <section id="facts" data-testid="page-facts">${"中文🌐".repeat(410)}</section>
      <input type="password" value="private-password">
      <textarea>private-value</textarea>
      <a href="/details?token=private-query">Details</a>
      <a id="download-file" href="/sample-download.txt">Download fixture</a>
      <a id="open-linked" href="http://localhost:${server.address().port}/linked" target="_blank" rel="opener">Open linked page</a>
      <input id="input" value="old">
      <button id="save">Save</button>
      <button id="dialog">Open dialog</button>
      <input id="upload" type="file" hidden>
      <table id="sales"><thead><tr><th colspan="2">Sales</th></tr></thead>
        <tbody><tr><td rowspan="2">North</td><td>2</td></tr><tr><td>7</td></tr></tbody>
      </table>
      <div id="shadow"></div>
      <iframe src="/frame"></iframe>
      <p id="status">Pending</p>
    </main>
    <script>
      document.querySelector("#shadow").attachShadow({ mode: "open" }).innerHTML =
        '<button id="shadow-button">Shadow button</button>';
      document.querySelector("#input").addEventListener("input", (e) =>
        document.querySelector("#input").dataset.trusted = String(e.isTrusted));
      document.querySelector("#dialog").addEventListener("click", () => {
        document.querySelector("#status").textContent = confirm("Proceed?") ? "accepted" : "dismissed";
      });
      document.querySelector("#save").addEventListener("click", async (e) => {
        const result = await fetch("/submit?token=private-query", {
          method: "POST",
          headers: { "Content-Type": "application/json", Authorization: "Bearer private-authorization" },
          body: JSON.stringify({ name: document.querySelector("#input").value, password: "private-body" })
        });
        document.querySelector("#status").textContent = String(e.isTrusted) + ':' + result.status;
      });
    </script>`)
})

async function waitFor(fn) {
  for (let attempt = 0; attempt < 160; attempt++) {
    const result = await fn()
    if (result) return result
    if (browser?.exitCode != null)
      throw new Error(`Chrome 已退出（${browser.exitCode}）`)
    await delay(50)
  }
  throw new Error("等待 Chrome 测试条件超时")
}

try {
  const unpacked = join(profile, "extension")
  await cp(resolve("extensions/simo"), unpacked, { recursive: true })
  const worker = join(unpacked, "worker.js")
  // 只替换原生宿主，Chrome 加载实际扩展及其网页和调试工具。
  await writeFile(
    worker,
    'import "./test-native.js"\n' + (await readFile(worker, "utf8"))
  )
  const panelFile = join(unpacked, "panel.html")
  const panelHtml = await readFile(panelFile, "utf8")
  await writeFile(panelFile, "<!doctype html><title>SIMO test panel</title>")
  // 侧栏测试使用固定模型和文本渲染，不依赖本地生成的扩展资源。
  await writeFile(
    join(unpacked, "markdown.js"),
    `export const assistantModelGroups = () => [
      { value: "fixture", label: "Test Provider", children: [{ value: "fixture-model" }] }
    ];
    export const assistantModelSwitch = () => null;
    export const reasoningEffortLabels = {};
    export const renderMarkdown = text => text;`
  )
  await writeFile(
    join(unpacked, "test-native.js"),
    `
    let receive, active;
    const pending = new Map();
    const runs = new Map();
    const threads = new Map([["site-history", [{ role: "user", content: "同站点的历史消息" }]]]);
    const reply = (id, data) => queueMicrotask(() => receive({ type: "response", id, data }));
    const openSidePanel = chrome.sidePanel.open.bind(chrome.sidePanel);
    chrome.sidePanel.open = async options => {
      try {
        await openSidePanel(options);
        globalThis.fixturePanelOpenError = null;
      } catch (error) {
        globalThis.fixturePanelOpenError = error.message;
        throw error;
      }
    };
    chrome.runtime.connectNative = () => ({
      onMessage: { addListener(fn) { receive = fn } },
      onDisconnect: { addListener() {} },
      postMessage(message) {
        if (message.type === "tool-result") {
          const resolve = pending.get(message.id);
          pending.delete(message.id);
          resolve(message);
        } else if (message.method === "send") {
          active = message;
          runs.set(message.id, message);
          if (message.params.message) {
            const threadId = message.params.threadId || crypto.randomUUID();
            message.threadId = threadId;
            threads.set(threadId, [{ role: "user", content: {
              content: message.params.message, metadata: { sentAt: message.params.sentAt }
            } }]);
            queueMicrotask(() => receive({ type: "event", runId: message.id, event: { type: "thread", threadId } }));
          }
        } else if (message.method === "threads") {
          reply(message.id, { threads: Array.from(threads.keys(), id => ({ id, title: id })) });
        } else if (message.method === "messages") {
          reply(message.id, { messages: threads.get(message.params.threadId) || [] });
        } else if (message.method === "pair-profile") {
          queueMicrotask(() => receive({ type: "response", id: message.id, data: { profileKey: "fixture-profile-key" } }));
        } else {
          queueMicrotask(() => receive({ type: "response", id: message.id, data: {} }));
        }
      }
    });
    globalThis.fixtureReady = () => active?.id;
    globalThis.fixtureTool = (method, args, files) => new Promise(resolve => {
      const id = crypto.randomUUID();
      pending.set(id, resolve);
      receive({ type: "tool", id, runId: active.id, bindingId: active.params.bindingId, method, args, files });
    });
    globalThis.fixtureRun = id => runs.get(id)?.params;
    globalThis.fixtureDelta = (id, text) => receive({ type: "event", runId: id, event: { type: "text-delta", text } });
    globalThis.fixtureFinish = (data = {}, id = active.id) => {
      if (data.replyTiming && runs.get(id)?.threadId) {
        threads.get(runs.get(id).threadId).push({
          role: "assistant", content: { content: data.text, metadata: { replyTiming: data.replyTiming } }
        });
      }
      receive({ type: "response", id, data });
    };
    globalThis.fixtureEmptyInjection = () => {
      const executeScript = chrome.scripting.executeScript;
      chrome.scripting.executeScript = async (...args) => {
        chrome.scripting.executeScript = executeScript;
        const frames = await executeScript(...args);
        return frames.map(({ documentId }) => ({ documentId }));
      };
    };
  `
  )
  await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve))
  const origin = `http://127.0.0.1:${server.address().port}`
  browser = spawn(
    executable,
    [
      "--headless=new",
      "--disable-gpu",
      "--disable-background-networking",
      "--no-first-run",
      "--no-default-browser-check",
      "--enable-unsafe-extension-debugging",
      "--remote-debugging-pipe",
      `--user-data-dir=${profile}`,
      `${origin}/`
    ],
    {
      stdio: ["ignore", "ignore", "ignore", "pipe", "pipe"],
      windowsHide: true
    }
  )
  browser.once("exit", () => {
    for (const { reject } of pending.values())
      reject(new Error("Chrome 已退出"))
    pending.clear()
  })
  const send = (method, params = {}, sessionId) =>
    new Promise((resolve, reject) => {
      const id = ++serial
      pending.set(id, { resolve, reject })
      browser.stdio[3].write(
        JSON.stringify({ id, method, params, sessionId }) + "\0"
      )
    })
  let buffer = ""
  browser.stdio[4].setEncoding("utf8").on("data", (chunk) => {
    buffer += chunk
    let end
    while ((end = buffer.indexOf("\0")) !== -1) {
      const { id, error, result } = JSON.parse(buffer.slice(0, end))
      buffer = buffer.slice(end + 1)
      const waiter = pending.get(id)
      if (!waiter) continue
      pending.delete(id)
      if (error) waiter.reject(new Error(error.message))
      else waiter.resolve(result)
    }
  })
  const { id: extensionId } = await send("Extensions.loadUnpacked", {
    path: unpacked
  })
  const panelUrl = `chrome-extension://${extensionId}/panel.html`
  const pageTarget = await waitFor(async () => {
    const { targetInfos } = await send("Target.getTargets")
    return targetInfos.find(
      ({ type, url }) => type === "page" && url === `${origin}/`
    )
  })
  const { targetId: panelTargetId } = await send("Target.createTarget", {
    url: panelUrl,
    background: true
  })
  await send("Target.activateTarget", { targetId: pageTarget.targetId })
  const attach = async (targetId) =>
    (await send("Target.attachToTarget", { targetId, flatten: true })).sessionId
  const [pageSession, panelSession] = await Promise.all([
    attach(pageTarget.targetId),
    attach(panelTargetId)
  ])
  const evaluate = async (sessionId, expression) => {
    const { result, exceptionDetails } = await send(
      "Runtime.evaluate",
      {
        expression,
        returnByValue: true,
        awaitPromise: true
      },
      sessionId
    )
    if (exceptionDetails)
      throw new Error(
        exceptionDetails.exception?.description || exceptionDetails.text
      )
    return result.value
  }
  const inPage = (expression) => evaluate(pageSession, expression)
  await waitFor(() => inPage("document.readyState === 'complete'"))
  await waitFor(() =>
    evaluate(
      panelSession,
      `location.href === ${JSON.stringify(panelUrl)} && typeof chrome.runtime?.connect === "function"`
    )
  )
  await waitFor(() =>
    evaluate(
      panelSession,
      `chrome.tabs.query({ active: true, currentWindow: true }).then(([tab]) => tab.url === ${JSON.stringify(`${origin}/`)} && tab.status === "complete")`
    )
  )
  const firstTab = await evaluate(
    panelSession,
    "chrome.tabs.query({ active: true, currentWindow: true }).then(([tab]) => tab)"
  )
  const firstPanelUrl = `${panelUrl}?tabId=${firstTab.id}`
  await send("Page.navigate", { url: firstPanelUrl }, panelSession)
  await waitFor(() =>
    evaluate(panelSession, `location.href === ${JSON.stringify(firstPanelUrl)}`)
  )
  const binding = await evaluate(
    panelSession,
    `
    (async () => {
      await chrome.storage.local.set({ autoExecute: true });
      const port = globalThis.fixturePort = chrome.runtime.connect({ name: "browser-guide" });
      port.onMessage.addListener(message => {
        if (message.type === "approval") globalThis.fixtureApproval = message;
        if (message.type === "native-dialog") globalThis.fixtureDialog = message.open;
      });
      const response = await new Promise(resolve => {
        const id = crypto.randomUUID();
        port.onMessage.addListener(message => { if (message.id === id) resolve(message); });
        port.postMessage({ id, method: "scope" });
      });
      if (!response.data?.page) throw Error(JSON.stringify(response));
      const { page } = response.data;
      globalThis.fixtureSend = () => {
        const id = crypto.randomUUID();
        port.postMessage({ id, method: "send", params: { bindingId: page.id } });
        return id;
      };
      fixtureSend();
      return page;
    })()
  `
  )
  const workerTarget = await waitFor(async () => {
    const { targetInfos } = await send("Target.getTargets")
    return targetInfos.find(
      ({ type, url }) =>
        type === "service_worker" &&
        url === `chrome-extension://${extensionId}/worker.js`
    )
  })
  const workerSession = await attach(workerTarget.targetId)
  const inWorker = (expression) => evaluate(workerSession, expression)
  await waitFor(() => inWorker("fixtureReady()"))
  const toolbarClick = async (url) => {
    const { targetInfos } = await send("Target.getTargets", {
      filter: [{ type: "tab" }]
    })
    const target = targetInfos.find((item) => item.url === url)
    assert.ok(target, `未找到标签 ${url}`)
    await send("Extensions.triggerAction", {
      id: extensionId,
      targetId: target.targetId
    })
    await waitFor(() =>
      inWorker("typeof fixturePanelOpenError !== 'undefined'")
    )
    assert.equal(await inWorker("fixturePanelOpenError"), null)
    await inWorker("delete globalThis.fixturePanelOpenError")
  }
  await toolbarClick(`${origin}/`)
  assert.equal(
    await inWorker(
      `chrome.sidePanel.getOptions({tabId:${firstTab.id}}).then(options => options.path)`
    ),
    `panel.html?tabId=${firstTab.id}`
  )
  const sidePanels =
    'chrome.runtime.getContexts({ contextTypes: ["SIDE_PANEL"] })'
  const firstSidePanel = await waitFor(async () =>
    (await inWorker(sidePanels)).find(
      (context) => context.documentUrl === firstPanelUrl
    )
  )
  assert.equal(
    await inWorker(
      "chrome.sidePanel.getOptions({}).then(options => options.path)"
    ),
    undefined
  )
  const pairingUrl = `${origin}/browser-guide#test-ticket`
  const { targetId: pairingTarget } = await send("Target.createTarget", {
    url: pairingUrl,
    background: true
  })
  const pairingSession = await attach(pairingTarget)
  await waitFor(() =>
    evaluate(
      pairingSession,
      `location.href === ${JSON.stringify(pairingUrl)} && typeof chrome.runtime?.sendMessage === "function"`
    )
  )
  const paired = await evaluate(
    pairingSession,
    `new Promise(resolve => {
      const ticket = location.hash.slice(1);
      history.replaceState(null, "", location.pathname);
      chrome.runtime.sendMessage(${JSON.stringify(extensionId)}, { type: "pair-profile", ticket }, response => {
        resolve({ response, error: chrome.runtime.lastError?.message });
      });
    })`
  )
  assert.deepEqual(paired, { response: { connected: true } })
  assert.equal(
    await inWorker(
      'chrome.storage.local.get("profileKey").then(({ profileKey }) => profileKey)'
    ),
    "fixture-profile-key"
  )
  const rejected = await inPage(
    `new Promise(resolve => {
      chrome.runtime.sendMessage(${JSON.stringify(extensionId)}, { type: "pair-profile", ticket: "test-ticket" }, response => {
        resolve({ response, error: chrome.runtime.lastError?.message });
      });
    })`
  )
  assert.equal(rejected.response, undefined)
  assert.ok(rejected.error)
  await send("Target.closeTarget", { targetId: pairingTarget })
  const tool = async (method, args = {}, files = null) => {
    const reply = await inWorker(
      `fixtureTool(${JSON.stringify(method)}, ${JSON.stringify(args)}, ${JSON.stringify(files)})`
    )
    if (reply.error) throw new Error(reply.error)
    return reply.data
  }

  const first = await tool("read_page", {
    selector: "#facts",
    maxLength: 1000
  })
  const beforeEdit = await inPage('document.querySelector("#facts").outerHTML')
  await inPage('document.querySelector("#facts").append("后来添加的字段")')
  const next = await tool("read_page", {
    captureId: first.captureId,
    offset: first.nextOffset
  })
  assert.ok(
    first.html.startsWith('<section id="facts" data-testid="page-facts">')
  )
  assert.equal(first.html + next.html, beforeEdit)
  assert.equal(next.captureId, first.captureId)
  assert.match(
    (await tool("read_page", { selector: "#facts" })).html,
    /后来添加的字段/
  )
  await assert.rejects(
    tool("read_page", { captureId: first.captureId, selector: "#input" }),
    /范围不匹配/
  )
  assert.equal(next.nextOffset, null)
  assert.equal(first.tabId, binding.id)
  const listing = await tool("inspect_page")
  assert.match(listing.html, /<html/)
  assert.equal(
    await inPage(
      `getComputedStyle(document.querySelector("[data-simo-control]")).pointerEvents`
    ),
    "none"
  )
  assert.doesNotMatch(listing.html, /data-simo-control/)
  const fields = await tool("read_fields", {
    fields: [
      { name: "状态", selector: "#status", field: "text" },
      { name: "详情", selector: 'a[href^="/details"]', field: "href" },
      { name: "敏感字段", selector: "input[type=password]", field: "exists" }
    ]
  })
  assert.deepEqual(fields.fields, [
    { name: "状态", matches: 1, values: ["Pending"], truncated: false },
    {
      name: "详情",
      matches: 1,
      values: [`${origin}/details`],
      truncated: false
    },
    { name: "敏感字段", matches: 0, value: false }
  ])
  const table = await tool("read_table", { selector: "#sales", limit: 2 })
  assert.equal(table.rowCount, 3)
  assert.equal(table.nextOffset, 2)
  assert.equal(table.rows[0].cells[0].colSpan, 2)
  assert.equal(table.rows[1].cells[0].rowSpan, 2)
  const lastRow = await tool("read_table", {
    selector: "#sales",
    offset: table.nextOffset
  })
  assert.equal(lastRow.rows[0].cells[0].text, "7")
  assert.equal(lastRow.nextOffset, null)
  assert.doesNotMatch(listing.html, /private-/)
  assert.ok(
    listing.elements.some((node) => node.name === "Shadow button" && node.ref)
  )
  const frame = listing.elements.find((node) => node.name === "Frame button")
  assert.equal(frame.frameUrl, `${origin}/frame`)
  assert.ok(listing.frames.some((item) => item.accessible))
  await assert.rejects(tool("read_page", { selector: "[" }), /querySelectorAll/)
  await assert.rejects(tool("read_page", { selector: ".missing" }), /匹配到 0/)
  await inWorker("fixtureEmptyInjection(); true")
  await assert.rejects(tool("read_page"), /网页工具未返回执行结果/)

  const baseline = await tool("inspect_network", { clear: true })
  const filled = await tool("fill_element", {
    target: { selector: "#input" },
    text: "新的值",
    clear: true
  })
  assert.equal(filled.verification.status, "matched")
  assert.equal(await inPage('document.querySelector("#input").value'), "新的值")
  assert.equal(
    await inPage('document.querySelector("#input").dataset.trusted'),
    "true"
  )
  const clicked = await tool("click_element", {
    target: { selector: "#save" }
  })
  assert.match(clicked.verification.page.html, /true:201/)
  const request = await waitFor(async () =>
    (
      await tool("inspect_network", {
        since: baseline.nextSince
      })
    ).requests.find((item) => item.response?.bodyState === "available")
  )
  assert.equal(request.method, "POST")
  assert.equal(request.response.status, 201)
  assert.equal(request.response.headers["x-trace-id"], "test-trace")
  assert.equal(JSON.parse(request.requestBody).name, "新的值")
  assert.equal(JSON.parse(request.response.body).status, "saved")
  assert.doesNotMatch(JSON.stringify(request), /private-/)
  assert.equal(
    (await tool("inspect_network", { includeBodies: false })).requests.find(
      (item) => item.sequence === request.sequence
    ).response.body,
    undefined
  )
  assert.equal(
    (await tool("inspect_network", { since: request.sequence })).requests
      .length,
    0
  )
  assert.equal(sentRequests, 1)
  const uploadFile = join(profile, "upload-fixture.txt")
  await writeFile(uploadFile, "SIMO 上传测试")
  const staleUpload = await tool("prepare_upload", { selector: "#upload" })
  await inPage(`(() => {
    const input = document.querySelector("#upload");
    input.replaceWith(input.cloneNode());
  })()`)
  await assert.rejects(
    tool("upload_files", { selector: "#upload", uploadTarget: staleUpload }, [
      uploadFile
    ]),
    /文件输入框已变化/
  )
  const uploadTarget = await tool("prepare_upload", { selector: "#upload" })
  const upload = await tool(
    "upload_files",
    { selector: "#upload", uploadTarget },
    [uploadFile]
  )
  assert.equal(upload.fileCount, 1)
  assert.equal(upload.verification.status, "matched")
  assert.equal(upload.actionReceipt.state, "settled")
  assert.ok(!JSON.stringify(upload).includes("upload-fixture.txt"))
  assert.equal(
    await inPage('document.querySelector("#upload").files[0].text()'),
    "SIMO 上传测试"
  )
  const downloadDirectory = join(profile, "downloads")
  await send("Browser.setDownloadBehavior", {
    behavior: "allow",
    downloadPath: downloadDirectory
  })
  const download = await tool("download_file", {
    target: { selector: "#download-file" }
  })
  assert.equal(download.actionReceipt.state, "settled")
  const saved = await waitFor(async () => {
    const result = await tool("download_status", {
      downloadId: download.downloadId
    })
    return result.state === "complete" ? result : null
  })
  assert.equal(saved.name, "sample-download.txt")
  assert.equal(
    await readFile(join(downloadDirectory, saved.name), "utf8"),
    "SIMO 下载测试"
  )
  const unrelatedDownload = await inWorker(`chrome.downloads.download({
    url: ${JSON.stringify(`${origin}/sample-download.txt`)}
  })`)
  await assert.rejects(
    tool("download_status", { downloadId: unrelatedDownload }),
    /不属于当前任务/
  )
  // 仿真页面复用节点及人工切换焦点，确认后的旧操作必须在派发前中止。
  await inWorker("chrome.storage.local.set({ autoExecute: false })")
  const waitForApproval = () =>
    waitFor(() =>
      evaluate(
        panelSession,
        `(() => {
        const approval = globalThis.fixtureApproval;
        delete globalThis.fixtureApproval;
        return approval?.id;
      })()`
      )
    )
  const approve = (id) =>
    evaluate(
      panelSession,
      `fixturePort.postMessage({
      id: crypto.randomUUID(), method: "approve",
      params: { id: ${JSON.stringify(id)}, approved: true }
    })`
    )
  const staleClick = assert.rejects(
    tool("click_element", { target: { selector: "#save" } }),
    /确认后目标元素或焦点已变化/
  )
  const clickApproval = await waitForApproval()
  await inPage('document.querySelector("#save").textContent = "Replace"')
  await approve(clickApproval)
  await staleClick
  assert.equal(sentRequests, 1)
  await inPage('document.querySelector("#save").textContent = "Save"')
  const staleCondition = assert.rejects(
    tool("click_element", {
      target: { selector: "#save" },
      expect: [
        { target: { selector: "#status" }, field: "text", equals: "true:201" }
      ]
    }),
    /网页操作条件 1 已变化/
  )
  const conditionApproval = await waitForApproval()
  await inPage('document.querySelector("#status").textContent = "金额已变化"')
  await approve(conditionApproval)
  await staleCondition
  assert.equal(sentRequests, 1)
  await inPage('document.querySelector("#status").textContent = "true:201"')

  await inPage('document.querySelector("#input").focus()')
  const staleKey = assert.rejects(
    tool("press_key", { key: "x" }),
    /确认后目标元素或焦点已变化/
  )
  const keyApproval = await waitForApproval()
  await inPage('document.querySelector("textarea").focus()')
  await approve(keyApproval)
  await staleKey
  assert.equal(
    await inPage('document.querySelector("textarea").value'),
    "private-value"
  )
  await inWorker("chrome.storage.local.set({ autoExecute: true })")

  const waited = await tool("wait_for_page", {
    state: "visible",
    selector: "#status"
  })
  assert.equal(waited.ready, true)
  assert.match(waited.html, /true:201/)
  await inPage(`(() => {
    const button = document.querySelector("#save");
    button.disabled = true;
    setTimeout(() => { button.disabled = false }, 300);
  })()`)
  assert.equal(
    (await tool("wait_for_page", { state: "enabled", selector: "#save" }))
      .ready,
    true
  )
  assert.equal(
    (await tool("wait_for_page", { state: "detached", selector: ".missing" }))
      .ready,
    true
  )
  const script = await tool("execute_page_script", {
    script:
      "const title = await Promise.resolve(document.title); return { title }"
  })
  assert.deepEqual(script.result, { title: "SIMO fixture" })
  await send("Page.enable", {}, pageSession)
  const dialog = tool("click_element", {
    target: { selector: "#dialog" }
  }).catch((error) => ({ error: error.message }))
  await waitFor(() =>
    evaluate(panelSession, "globalThis.fixtureDialog === true")
  )
  await send("Page.handleJavaScriptDialog", { accept: false }, pageSession)
  await waitFor(() =>
    evaluate(panelSession, "globalThis.fixtureDialog === false")
  )
  const dialogResult = await dialog
  assert.equal(dialogResult.error, undefined)
  assert.match(dialogResult.verification.page.html, /dismissed/)
  const interrupted = await tool("execute_page_script", {
    script:
      'window.fixtureFailures = (window.fixtureFailures ?? 0) + 1; throw Error("fixture")'
  })
  assert.equal(interrupted.actionReceipt.state, "unknown")
  assert.match(interrupted.actionError, /fixture/)
  assert.equal(await inPage("window.fixtureFailures"), 1)
  await assert.rejects(
    tool("click_element", { target: { selector: "#save" } }),
    /尚未核对/
  )
  assert.equal(sentRequests, 1)
  assert.equal(
    (await tool("read_action_receipts")).receipts[0].id,
    interrupted.actionReceipt.id
  )
  assert.equal(
    (
      await tool("reconcile_action", {
        receiptId: interrupted.actionReceipt.id
      })
    ).actionReceipt.state,
    "reconciled"
  )
  assert.equal(await inPage("window.fixtureFailures"), 1)

  const orphaned = "76cd05a0-89b4-4af9-a541-68fa9ff3a148"
  await inWorker(`(async () => {
    const { simoActionJournal } = await chrome.storage.local.get("simoActionJournal");
    await chrome.storage.local.set({
      simoActionJournal: [...simoActionJournal, {
        id: ${JSON.stringify(orphaned)}, origin: ${JSON.stringify(origin)},
        method: "click_element", state: "dispatched", createdAt: Date.now()
      }]
    });
  })()`)
  assert.equal(
    (await tool("read_action_receipts")).receipts[0].state,
    "unknown"
  )
  await tool("reconcile_action", { receiptId: orphaned })
  await inWorker(`(() => {
    const set = chrome.storage.local.set;
    chrome.storage.local.set = (items) => {
      if (!items.simoActionJournal) return set.call(chrome.storage.local, items);
      chrome.storage.local.set = set;
      return Promise.reject(new Error("fixture：操作凭据无法写入"));
    };
  })()`)
  await assert.rejects(
    tool("click_element", { target: { selector: "#save" } }),
    /操作凭据无法写入/
  )
  assert.equal(sentRequests, 1)
  const plan = await tool("browser_plan", {
    steps: [
      {
        method: "fill_element",
        args: { target: { selector: "#input" }, clear: true, text: "预填一遍" },
        waitAfter: { selector: "#impossible", state: "visible", timeoutMs: 100 }
      },
      { method: "click_element", args: { target: { selector: "#save" } } }
    ]
  })
  assert.equal(plan.status, "stopped")
  assert.equal(plan.stoppedAt, 1)
  assert.equal(plan.steps.length, 1)
  assert.equal(plan.steps[0].actionReceipt.state, "settled")
  assert.equal(plan.steps[0].ready, false)
  assert.equal(
    await inPage('document.querySelector("#input").value'),
    "预填一遍"
  )
  assert.equal(sentRequests, 1)
  const otherSite = new URL(origin)
  otherSite.hostname = "localhost"
  const hasAccess = async (url) =>
    (await tool("list_tabs")).tabs.find((tab) => tab.url === url)
  const manualUrl = new URL("/manual-share", otherSite).href
  const { targetId: manualTarget } = await send("Target.createTarget", {
    url: manualUrl
  })
  await waitFor(async () =>
    (
      await send("Target.getTargets", { filter: [{ type: "tab" }] })
    ).targetInfos.some((target) => target.url === manualUrl)
  )
  const automaticTab = await waitFor(() => hasAccess(manualUrl))
  assert.equal(
    (await tool("read_page", { tabId: automaticTab.tabId })).url,
    manualUrl
  )
  await inWorker("chrome.storage.local.set({ autoExecute: false })")
  assert.equal(await hasAccess(manualUrl), undefined)
  await assert.rejects(
    tool("read_page", { tabId: automaticTab.tabId }),
    /没有这个已授权的标签页/
  )
  await toolbarClick(manualUrl)
  const sharedTab = await waitFor(async () =>
    (await tool("list_tabs")).tabs.find((tab) => tab.url === manualUrl)
  )
  assert.equal(sharedTab.scope, "shared")
  assert.equal(
    (await tool("read_page", { tabId: sharedTab.tabId })).url,
    manualUrl
  )
  await send("Target.closeTarget", { targetId: manualTarget })

  await send("Target.activateTarget", { targetId: pageTarget.targetId })
  const clickingLink = tool("click_element", {
    target: { selector: "#open-linked" }
  })
  await approve(await waitForApproval())
  const linked = await clickingLink
  assert.equal(
    linked.verification.page?.url,
    new URL("/linked", otherSite).href,
    JSON.stringify(
      (await inWorker("chrome.tabs.query({})")).map(
        ({ url, id, openerTabId }) => ({ url, id, openerTabId })
      )
    )
  )
  assert.equal(
    (await tool("read_page", { tabId: linked.tabId })).url,
    linked.verification.page.url
  )

  const opening = tool("open_tab", {
    url: otherSite.href,
    disposition: "window",
    tabId: binding.id
  })
  await approve(await waitForApproval())
  const opened = await opening
  assert.equal(opened.opened, true)
  assert.ok(opened.tabId)
  const taskTabs = await tool("list_tabs")
  const taskTab = taskTabs.tabs.find((tab) => tab.tabId === opened.tabId)
  assert.equal(taskTab.scope, "task")
  assert.notEqual(taskTab.windowId, binding.windowId)
  assert.equal(
    await inPage('document.querySelector("[data-simo-control]") === null'),
    true
  )
  assert.match(
    (await tool("read_page", { tabId: opened.tabId })).url,
    /^http:\/\/localhost:/
  )
  assert.equal(
    (
      await tool("read_fields", {
        tabId: opened.tabId,
        fields: [{ name: "状态", selector: "#status", field: "text" }]
      })
    ).fields[0].values[0],
    "Pending"
  )
  assert.match((await tool("inspect_page")).url, /^http:\/\/localhost:/)
  assert.match(
    (await tool("inspect_page", { tabId: binding.id })).url,
    /^http:\/\/127\.0\.0\.1:/
  )
  assert.equal(
    (await tool("switch_tab", { tabId: opened.tabId })).targetTabId,
    opened.tabId
  )
  await inWorker("chrome.storage.local.set({ autoExecute: true })")
  await tool("close_tab", { tabId: opened.tabId })
  await tool("close_tab", { tabId: linked.tabId })
  const background = await tool("open_tab", {
    tabId: binding.id,
    url: `${origin}/capture-viewport`
  })
  assert.notEqual(background.tabId, binding.id)
  const screenshot = await tool("capture_page", { tabId: background.tabId })
  assert.equal(screenshot.tabId, background.tabId)
  const pixel = await inWorker(`(async () => {
    const source = await fetch("data:image/jpeg;base64," + ${JSON.stringify(screenshot.data)});
    const image = await createImageBitmap(await source.blob());
    const canvas = new OffscreenCanvas(1, 1);
    const context = canvas.getContext("2d");
    context.drawImage(image, Math.floor(image.width / 2), Math.floor(image.height / 2), 1, 1, 0, 0, 1, 1);
    return Array.from(context.getImageData(0, 0, 1, 1).data);
  })()`)
  assert.ok(pixel[1] > 140 && pixel[0] < 85 && pixel[2] < 120, pixel.join(","))
  await tool("close_tab", { tabId: background.tabId })
  await tool("inspect_page", { tabId: binding.id })
  await inWorker("fixtureFinish(); true")
  await waitFor(() =>
    inPage('document.querySelector("[data-simo-control]") === null')
  )
  const secondRun = await evaluate(panelSession, "fixtureSend()")
  await waitFor(() =>
    inWorker(`fixtureReady() === ${JSON.stringify(secondRun)}`)
  )
  assert.ok(
    (await tool("inspect_network")).requests.some(
      (item) =>
        item.requestId === request.requestId && item.response.status === 201
    )
  )
  await send("Target.detachFromTarget", { sessionId: pageSession })
  await inWorker("fixtureFinish(); true")
  await evaluate(panelSession, "fixturePort.disconnect(); true")
  await waitFor(() =>
    inWorker(
      `chrome.debugger.getTargets().then(targets => !targets.find(target => target.tabId === ${binding.tabId})?.attached)`
    )
  )
  await writeFile(panelFile, panelHtml)
  await send("Page.reload", { ignoreCache: true }, panelSession)
  const inPanel = (expression) => evaluate(panelSession, expression)
  await send("Target.activateTarget", { targetId: pageTarget.targetId })
  await waitFor(() =>
    inPanel(`document.querySelector("#history-domain")?.textContent === "127.0.0.1"
      && document.querySelector("#model").value === "fixture-model"`)
  )
  // 在真实 Chrome 中检查输入框随粘贴内容增长，到达上限后仍能滚动。
  const promptSize = (text) =>
    inPanel(`(() => {
      const prompt = document.querySelector("#prompt");
      prompt.value = ${JSON.stringify(text)};
      prompt.dispatchEvent(new InputEvent("input", { inputType: "insertFromPaste", bubbles: true }));
      return { height: prompt.clientHeight, contentHeight: prompt.scrollHeight,
        min: parseFloat(getComputedStyle(prompt).minHeight),
        max: parseFloat(getComputedStyle(prompt).maxHeight) };
    })()`)
  const emptyPrompt = await promptSize("")
  assert.equal(emptyPrompt.height, emptyPrompt.min)
  const growingPrompt = await promptSize("第一行\n第二行\n第三行\n第四行")
  assert.ok(growingPrompt.height > emptyPrompt.height)
  assert.equal(growingPrompt.height, growingPrompt.contentHeight)
  const cappedPrompt = await promptSize("粘贴的一行内容\n".repeat(48))
  assert.ok(Math.abs(cappedPrompt.height - cappedPrompt.max) <= 1)
  assert.ok(cappedPrompt.contentHeight > cappedPrompt.height)
  assert.equal((await promptSize("删到只剩一行")).height, emptyPrompt.height)
  await inPanel(`(() => {
    const prompt = document.querySelector("#prompt");
    prompt.value = "正在原站点运行的测试任务";
    prompt.dispatchEvent(new Event("input", { bubbles: true }));
    document.querySelector("#compose").requestSubmit();
  })()`)
  const firstConversation = await waitFor(() =>
    inWorker(
      `fixtureReady() !== ${JSON.stringify(secondRun)} && fixtureReady()`
    )
  )
  const secondUrl = new URL("/second-tab", origin).href
  const { targetId: otherTab } = await send("Target.createTarget", {
    url: secondUrl
  })
  await send("Target.activateTarget", { targetId: otherTab })
  const secondTab = await waitFor(() =>
    inPanel(`chrome.tabs.query({ active: true, currentWindow: true }).then(([tab]) =>
      tab?.url === ${JSON.stringify(secondUrl)} ? tab : null
    )`)
  )
  const secondPanelUrl = `${panelUrl}?tabId=${secondTab.id}`
  assert.equal(secondTab.windowId, firstTab.windowId)
  assert.equal(
    await inWorker(
      `chrome.sidePanel.getOptions({tabId:${secondTab.id}}).then(options => options.path)`
    ),
    undefined
  )
  assert.ok(
    !(await inWorker(sidePanels)).some(
      (context) => context.documentUrl === secondPanelUrl
    )
  )
  assert.equal(
    await inPanel('document.querySelector("#history-domain").textContent'),
    "127.0.0.1"
  )
  await toolbarClick(secondUrl)
  await waitFor(async () =>
    (await inWorker(sidePanels)).some(
      (context) => context.documentUrl === secondPanelUrl
    )
  )
  // 同站点的新标签从空白对话开始，两个任务独立收流并记住所选会话。
  const { targetId: secondChat } = await send("Target.createTarget", {
    url: secondPanelUrl,
    background: true
  })
  const secondChatSession = await attach(secondChat)
  const inSecondChat = (expression) => evaluate(secondChatSession, expression)
  await waitFor(() =>
    inSecondChat(`document.querySelector("#model")?.value === "fixture-model"
      && !document.querySelector("#new-thread").disabled
      && document.querySelector(".history-select")`)
  )
  assert.equal(
    await inSecondChat(
      'document.querySelector("#messages").textContent.trim()'
    ),
    ""
  )
  await inSecondChat(`(() => {
    const prompt = document.querySelector("#prompt");
    prompt.value = "第二个标签的独立问题";
    prompt.dispatchEvent(new Event("input", { bubbles: true }));
    document.querySelector("#compose").requestSubmit();
  })()`)
  const secondConversation = await waitFor(() =>
    inWorker(
      `fixtureReady() !== ${JSON.stringify(firstConversation)} && fixtureReady()`
    )
  )
  for (const [runId, tab] of [
    [firstConversation, firstTab],
    [secondConversation, secondTab]
  ]) {
    const params = await inWorker(`fixtureRun(${JSON.stringify(runId)})`)
    assert.equal(params.tabId, tab.id)
    assert.equal(params.threadId, null)
  }
  await inWorker(`fixtureDelta(${JSON.stringify(firstConversation)}, "仅在首个标签");
    fixtureDelta(${JSON.stringify(secondConversation)}, "仅在第二标签"); true`)
  await send("Target.activateTarget", { targetId: secondChat })
  await waitFor(() =>
    inSecondChat(
      `document.querySelector("#messages").textContent.includes("仅在第二标签")`
    )
  )
  await send("Target.activateTarget", { targetId: panelTargetId })
  await waitFor(() =>
    inPanel(
      `document.querySelector("#messages").textContent.includes("仅在首个标签")`
    )
  )
  assert.equal(
    await inSecondChat(
      `document.querySelector("#messages").textContent.includes("仅在首个标签")`
    ),
    false
  )
  const remembered = (
    tab
  ) => `chrome.storage.session.get("threads-${tab.id}").then(
    data => new Map(data["threads-${tab.id}"]).get("127.0.0.1"))`
  const firstThread = await waitFor(() => inWorker(remembered(firstTab)))
  const secondThread = await waitFor(() => inWorker(remembered(secondTab)))
  assert.notEqual(firstThread, secondThread)
  const sentAt = (
    await inWorker(`fixtureRun(${JSON.stringify(secondConversation)})`)
  ).sentAt
  const replyTiming = { at: sentAt + 1234, durationMs: 1234 }
  await inWorker(
    `fixtureFinish({ text: "第二个标签的最终结果", replyTiming: ${JSON.stringify(replyTiming)} }, ${JSON.stringify(secondConversation)}); true`
  )
  await waitFor(() =>
    inSecondChat(
      `document.querySelector("#messages").textContent.includes("第二个标签的最终结果")`
    )
  )
  const userMessage = '.message[data-role="user"]'
  const assistantMessage = '.message[data-role="assistant"]'
  assert.equal(
    await inSecondChat(
      `document.querySelector(${JSON.stringify(`${userMessage} time`)}).dateTime`
    ),
    new Date(sentAt).toISOString()
  )
  assert.match(
    await inSecondChat(
      `document.querySelector(${JSON.stringify(`${assistantMessage} .message-actions`)}).textContent`
    ),
    /耗时 1\.2 秒/
  )
  assert.equal(
    await inSecondChat(`(async () => {
      Object.defineProperty(navigator, "clipboard", {value: {
        writeText: async (value) => { globalThis.copiedText = value; }
      }});
      document.querySelector(${JSON.stringify(`${userMessage} button[aria-label="复制消息"]`)}).click();
      return globalThis.copiedText;
    })()`),
    "第二个标签的独立问题"
  )
  assert.equal(await inPanel('document.querySelector("#stop").hidden'), false)
  await send("Page.reload", { ignoreCache: true }, secondChatSession)
  await waitFor(() =>
    inSecondChat(
      `document.querySelector("#messages")?.textContent.includes("第二个标签的独立问题")
        && document.querySelector(${JSON.stringify(`${assistantMessage} time`)})?.dateTime === ${JSON.stringify(new Date(replyTiming.at).toISOString())}`
    )
  )
  await send("Target.closeTarget", { targetId: secondChat })
  await send("Target.activateTarget", { targetId: otherTab })
  await inWorker(`chrome.sidePanel.close({ tabId: ${secondTab.id} })`)
  await waitFor(
    async () =>
      !(await inWorker(sidePanels)).some(
        (context) => context.documentUrl === secondPanelUrl
      )
  )
  await send("Target.activateTarget", { targetId: pageTarget.targetId })
  const restoredSidePanel = await waitFor(async () =>
    (await inWorker(sidePanels)).find(
      (context) => context.documentUrl === firstPanelUrl
    )
  )
  assert.equal(restoredSidePanel.documentId, firstSidePanel.documentId)
  await send("Target.closeTarget", { targetId: otherTab })

  // 同一个标签内跨站导航时，仍要保留原任务并展示新站点的记录。
  const originalSession = await attach(pageTarget.targetId)
  await send("Page.navigate", { url: otherSite.href }, originalSession)
  await waitFor(() =>
    inPanel(`document.querySelector("#history-domain").textContent === "localhost"
      && !document.querySelector("#background-run").hidden`)
  )
  assert.equal(
    await inPanel(`document.querySelector("#messages").textContent.trim()`),
    ""
  )
  assert.equal(await inPanel(`document.querySelector("#stop").hidden`), false)
  await inWorker(
    `fixtureFinish({ text: "原任务的最终结果" }, ${JSON.stringify(firstConversation)}); true`
  )
  await waitFor(() =>
    inPanel(`document.querySelector("#background-run").textContent.includes("原任务的最终结果")
      && document.querySelector("#history-domain").textContent === "localhost"`)
  )
  await send("Page.navigate", { url: `${origin}/details` }, originalSession)
  await waitFor(() =>
    inPanel(`document.querySelector("#history-domain").textContent === "127.0.0.1"
      && document.querySelector("#background-run").hidden`)
  )
  const activeDocument = `chrome.storage.session.get("page-${firstTab.id}").then(
    stored => stored["page-${firstTab.id}"]?.documentId
  )`
  const previousDocument = await waitFor(() => inPanel(activeDocument))
  await send("Page.reload", { ignoreCache: true }, originalSession)
  await waitFor(async () => {
    const documentId = await inPanel(activeDocument)
    return documentId && documentId !== previousDocument
  })
  console.log(
    "Chrome 扩展验证通过：同站点标签页独立对话、并发流式回复、会话恢复和跨站任务保留"
  )
  await send("Browser.close")
} finally {
  if (browser && browser.exitCode === null && browser.kill())
    await once(browser, "exit")
  server.closeAllConnections()
  await new Promise((resolve) => server.close(resolve))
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
