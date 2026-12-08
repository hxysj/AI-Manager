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
      <input id="input" value="old">
      <button id="save">Save</button>
      <div id="shadow"></div>
      <iframe src="/frame"></iframe>
      <p id="status">Pending</p>
    </main>
    <script>
      document.querySelector("#shadow").attachShadow({ mode: "open" }).innerHTML =
        '<button id="shadow-button">Shadow button</button>';
      document.querySelector("#input").addEventListener("input", (e) =>
        document.querySelector("#input").dataset.trusted = String(e.isTrusted));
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
    const threads = new Map([["site-history", "同站点的历史消息"]]);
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
            threads.set(threadId, message.params.message);
            queueMicrotask(() => receive({ type: "event", runId: message.id, event: { type: "thread", threadId } }));
          }
        } else if (message.method === "threads") {
          reply(message.id, { threads: Array.from(threads.keys(), id => ({ id, title: id })) });
        } else if (message.method === "messages") {
          reply(message.id, { messages: [{ role: "user", content: threads.get(message.params.threadId) }] });
        } else if (message.method === "pair-profile") {
          queueMicrotask(() => receive({ type: "response", id: message.id, data: { profileKey: "fixture-profile-key" } }));
        } else {
          queueMicrotask(() => receive({ type: "response", id: message.id, data: {} }));
        }
      }
    });
    globalThis.fixtureReady = () => active?.id;
    globalThis.fixtureTool = (method, args) => new Promise(resolve => {
      const id = crypto.randomUUID();
      pending.set(id, resolve);
      receive({ type: "tool", id, runId: active.id, bindingId: active.params.bindingId, method, args });
    });
    globalThis.fixtureRun = id => runs.get(id)?.params;
    globalThis.fixtureDelta = (id, text) => receive({ type: "event", runId: id, event: { type: "text-delta", text } });
    globalThis.fixtureFinish = (data = {}, id = active.id) => receive({ type: "response", id, data });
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
  const tool = async (method, args = {}) => {
    const reply = await inWorker(
      `fixtureTool(${JSON.stringify(method)}, ${JSON.stringify(args)})`
    )
    if (reply.error) throw new Error(reply.error)
    return reply.data
  }

  const first = await tool("read_page", {
    selector: "#facts",
    maxLength: 1000
  })
  const next = await tool("read_page", {
    selector: "#facts",
    offset: first.nextOffset
  })
  assert.ok(
    first.html.startsWith('<section id="facts" data-testid="page-facts">')
  )
  assert.equal(
    first.html + next.html,
    await inPage('document.querySelector("#facts").outerHTML')
  )
  assert.equal(next.nextOffset, null)
  assert.equal(first.tabId, binding.id)
  const listing = await tool("inspect_page")
  assert.match(listing.html, /<html/)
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
  const waited = await tool("wait_for_page", {
    state: "visible",
    selector: "#status"
  })
  assert.equal(waited.ready, true)
  assert.match(waited.html, /true:201/)
  const script = await tool("execute_page_script", {
    script:
      "const title = await Promise.resolve(document.title); return { title }"
  })
  assert.deepEqual(script.result, { title: "SIMO fixture" })
  await assert.rejects(
    tool("execute_page_script", {
      script:
        'window.fixtureFailures = (window.fixtureFailures ?? 0) + 1; throw Error("fixture")'
    }),
    /fixture/
  )
  assert.equal(await inPage("window.fixtureFailures"), 1)
  const otherSite = new URL(origin)
  otherSite.hostname = "localhost"
  const opened = await tool("open_tab", { url: otherSite.href })
  assert.equal(opened.opened, true)
  assert.equal(opened.verification.page, undefined)
  assert.match(opened.verification.issue, /授权/)
  await inWorker("fixtureFinish(); true")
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
  await inWorker(
    `fixtureFinish({ text: "第二个标签的最终结果" }, ${JSON.stringify(secondConversation)}); true`
  )
  await waitFor(() =>
    inSecondChat(
      `document.querySelector("#messages").textContent.includes("第二个标签的最终结果")`
    )
  )
  assert.equal(await inPanel('document.querySelector("#stop").hidden'), false)
  await send("Page.reload", { ignoreCache: true }, secondChatSession)
  await waitFor(() =>
    inSecondChat(
      `document.querySelector("#messages")?.textContent.includes("第二个标签的独立问题")`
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
