import assert from "node:assert/strict"
import { execFile } from "node:child_process"
import { once } from "node:events"
import { mkdtemp, realpath, rm } from "node:fs/promises"
import { createServer } from "node:http"
import { tmpdir } from "node:os"
import { basename, dirname, join } from "node:path"
import { promisify } from "node:util"
import { build } from "esbuild"

const temp = await realpath(tmpdir())
const root = await mkdtemp(join(temp, "zhishu-qianwen-"))
const chromePath =
  process.env.CHROME_PATH ||
  "C:/Program Files/Google/Chrome/Application/chrome.exe"
const server = createServer()

try {
  const { outputFiles } = await build({
    entryPoints: ["extensions/zhishu/adapter-source/src/content/qianwen.ts"],
    bundle: true,
    platform: "browser",
    format: "iife",
    target: "chrome116",
    write: false
  })

  server.on("request", (request, response) => {
    if (request.url === "/adapter.js") {
      response.setHeader("content-type", "text/javascript")
      response.end(outputFiles[0].text)
      return
    }
    response.setHeader("content-type", "text/html; charset=utf-8")
    response.end(String.raw`<!doctype html>
<meta charset="utf-8">
<style>
  body { font: 14px sans-serif; }
  button, [role="tab"], [role="textbox"], .chat-round { display: block; min-height: 24px; }
  [role="textbox"] { min-height: 40px; border: 1px solid #888; white-space: pre-wrap; }
  [hidden] { display: none !important; }
</style>
<header>
  <button id="model" aria-haspopup="listbox">Qwen-快速</button>
  <div role="tablist" aria-label="对话模式">
    <button role="tab" aria-selected="true">快速</button>
    <button role="tab" aria-selected="false">千问Go!</button>
  </div>
  <button id="thinking" aria-pressed="false">思考研究</button>
</header>
<nav>
  <button aria-pressed="false">千问Go!工作</button>
  <button aria-pressed="false">AI生视频</button>
  <button aria-pressed="false">PPT创作</button>
  <button aria-pressed="false">AI生图</button>
  <button aria-pressed="false">代码</button>
  <button aria-pressed="false">翻译</button>
  <button aria-pressed="false">AI写作</button>
  <button aria-pressed="false">录音纪要</button>
  <button aria-pressed="false">千问高考</button>
  <button aria-pressed="false">音视频速读</button>
  <button>更多</button>
</nav>
<aside><div class="recent">最近对话</div><button id="login">登录</button></aside>
<main class="message-list-container" id="messages"></main>
<div id="composer">
  <div role="textbox" aria-multiline="true" contenteditable="true" data-placeholder="向千问提问"></div>
  <button id="send" aria-label="发送消息" disabled>发送消息</button>
  <button id="stop" aria-label="停止回答" hidden>停止回答</button>
</div>
<output id="result"></output>
<script>
  let listener
  const events = []
  window.addEventListener("error", (event) => {
    document.querySelector("#result").textContent =
      "WINDOW_ERROR:" + event.message + " @" + event.lineno + ":" + event.colno
  })
  window.addEventListener("unhandledrejection", (event) => {
    document.querySelector("#result").textContent =
      "PROMISE_ERROR:" + event.reason
  })
  const fakeRuntime = {
    id: "fixture",
    onMessage: { addListener(callback) { listener = callback } },
    sendMessage(event) { events.push(event); return Promise.resolve() }
  }
  try {
    Object.defineProperty(window, "chrome", {
      configurable: true,
      value: { runtime: fakeRuntime }
    })
  } catch {
    Object.defineProperty(window.chrome, "runtime", {
      configurable: true,
      value: fakeRuntime
    })
  }
</script><script src="/adapter.js"></script>
<script>
  const $ = (selector, root = document) => root.querySelector(selector)
  const all = (selector, root = document) => Array.from(root.querySelectorAll(selector))
  const result = $("#result")
  const editor = $('[role="textbox"]')
  const sendButton = $("#send")
  const stopButton = $("#stop")
  const messages = $("#messages")
  const modelButton = $("#model")
  let posted = []
  let sendCount = 0
  let pendingRound
  const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
  const expect = (condition, message) => { if (!condition) throw Error(message) }
  const status = async () => {
    const start = events.length
    listener({ action: "CHECK_STATUS", provider: "qianwen" }, {}, () => {})
    await delay(25)
    return events
      .slice(start)
      .filter((event) => event.action === "STATUS_REPORT")
      .at(-1)?.payload
  }
  const send = (id, text, settings) => new Promise((resolve) => listener({
    action: "SEND_MESSAGE",
    provider: "qianwen",
    requestId: id,
    workflowId: id,
    payload: { text, pathname: location.pathname, qianwenSettings: settings }
  }, {}, resolve))
  const done = (id) => events.find((event) => event.action === "RESPONSE_DONE" && event.requestId === id)
  const chunks = (id) => events.filter((event) => event.action === "RESPONSE_CHUNK" && event.requestId === id)
  const accepted = (id) => events.some((event) =>
    event.action === "PROVIDER_REQUEST_STATE" &&
    event.requestId === id &&
    event.payload.state === "submission_accepted"
  )
  const selectedModel = () => modelButton.textContent.trim()

  modelButton.addEventListener("click", () => {
    if ($("#model-options")) return
    const options = document.createElement("div")
    options.id = "model-options"
    options.setAttribute("role", "listbox")
    for (const model of ["Qwen-快速", "Qwen3.7-Max"]) {
      const option = document.createElement("button")
      option.setAttribute("role", "option")
      option.textContent = model
      option.addEventListener("click", () => {
        modelButton.textContent = model
        options.remove()
      })
      options.append(option)
    }
    modelButton.after(options)
  })

  all('[role="tab"]').forEach((tab) => tab.addEventListener("click", () => {
    all('[role="tab"]').forEach((item) => item.setAttribute("aria-selected", String(item === tab)))
  }))
  all('button[aria-pressed]').forEach((button) => button.addEventListener("click", () => {
    button.setAttribute("aria-pressed", String(button.getAttribute("aria-pressed") !== "true"))
  }))

  editor.addEventListener("input", () => {
    const draft = editor.textContent || ""
    if (!draft.trim()) {
      editor.replaceChildren()
      sendButton.disabled = true
      return
    }
    editor.replaceChildren(...draft.split("\n").map((line) => {
      const paragraph = document.createElement("p")
      if (line) paragraph.textContent = line
      else paragraph.append(document.createElement("br"))
      return paragraph
    }))
    sendButton.disabled = false
  })
  sendButton.addEventListener("click", () => {
    sendCount++
    const prompt = editor.innerText
    posted.push(prompt)
    editor.replaceChildren()
    editor.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "deleteContentBackward" }))
    sendButton.disabled = true
    const round = document.createElement("div")
    round.className = "chat-round"
    round.innerHTML = '<div class="message-card-wrap question"><div class="question-text-card"></div></div>'
    round.querySelector(".question-text-card").textContent = prompt
    if (prompt.startsWith("fail")) {
      round.insertAdjacentHTML("beforeend", '<div class="qwen-error">请求异常，请检查网络连接</div>')
      stopButton.hidden = true
    } else {
      round.insertAdjacentHTML("beforeend",
        '<div class="chat-answers-card-wrap"><div class="answer-common-card"><div class="qk-markdown"></div></div></div>')
      stopButton.hidden = false
    }
    messages.append(round)
    pendingRound = round
  })

  function setResponse(round, text, complete) {
    const root = $(".qk-markdown", round)
    root.innerHTML = '<p class="qk-md-paragraph"><span class="qk-md-text"></span></p>'
    $(".qk-md-text", root).textContent = text
    if (complete) {
      root.classList.add("qk-markdown-complete")
      $(".qk-md-text", root).classList.add("complete")
      stopButton.hidden = true
    }
  }

  ;(async () => {
    history.replaceState({}, "", "/")
    const guest = await status()
    expect(guest.loggedIn === false && guest.guestReady === true,
      "访客有可用编辑器时应标记访客就绪，不得阻断发送")
    $("#login").remove()
    const account = document.createElement("button")
    account.setAttribute("aria-label", "用户菜单")
    account.innerHTML = '<img alt="用户头像">'
    document.body.append(account)
    expect((await status()).loggedIn === true, "检测到账户菜单和头像时应识别已登录")
    account.remove()
    const modal = document.createElement("dialog")
    modal.setAttribute("open", "")
    modal.setAttribute("aria-modal", "true")
    modal.textContent = "登录 验证码"
    document.body.append(modal)
    const modalState = await status()
    expect(modalState.loggedIn === false && modalState.guestReady !== true,
      "登录弹窗打开时应识别为未就绪: " + JSON.stringify(modalState))
    modal.remove()

    const firstSettings = {
      model: "Qwen3.7-Max",
      conversationMode: "qwen-go",
      thinkingResearch: true,
      toolMode: "code"
    }
    const firstPrompt = "请比较三种方案\n\n保留 Markdown **结构**"
    await send("qwen-first", firstPrompt, firstSettings)
    await delay(150)
    expect(selectedModel() === "Qwen3.7-Max", "发送前应切换到 Qwen3.7-Max")
    expect($('[role="tab"][aria-selected="true"]').textContent.trim() === "千问Go!",
      "发送前应切换顶部千问Go!对话模式")
    expect($("#thinking").getAttribute("aria-pressed") === "true",
      "发送前应打开思考研究")
    expect(all('button[aria-pressed="true"]').some((button) => button.textContent.trim() === "代码"),
      "发送前应切换代码工具模式")
    expect(sendCount === 1 && posted[0].includes("保留 Markdown"),
      "Slate 输入应先触发清空输入事件，再写入并提交完整文本")
    expect(accepted("qwen-first"), "新增 question round 和 answer placeholder 应确认本轮提交")

    setResponse(pendingRound, "第一轮回答正文", false)
    await delay(450)
    expect(chunks("qwen-first").some((event) => event.payload.includes("第一轮回答正文")),
      "应从本轮 answer-common-card 提取流式正文")
    expect(!done("qwen-first"), "正文未具备 qk-markdown-complete 时不能提前判定完成")
    setResponse(pendingRound, "第一轮回答正文", true)
    await delay(1200)
    expect(done("qwen-first")?.payload === "第一轮回答正文",
      "必须等待 qk-markdown-complete 和叶子 complete 后才完成")

    const secondSettings = {
      model: "Qwen-快速",
      conversationMode: "quick",
      thinkingResearch: false,
      toolMode: "none"
    }
    await send("qwen-second", firstPrompt, secondSettings)
    await delay(200)
    expect(selectedModel() === "Qwen-快速", "重复问题发送前应恢复所选模型")
    expect($('[role="tab"][aria-selected="true"]').textContent.trim() === "快速",
      "重复问题发送前应切回快速对话模式")
    expect($("#thinking").getAttribute("aria-pressed") === "false",
      "重复问题发送前应关闭思考研究")
    expect(all('button[aria-pressed="true"]').every((button) => button.textContent.trim() !== "代码"),
      "默认工具模式应清除先前激活的工具模式")
    const secondRound = pendingRound
    setResponse(secondRound, "第二轮回答", true)
    await delay(1100)
    expect(done("qwen-second")?.payload === "第二轮回答",
      "相同文本的第二次提问必须绑定最后一个 chat-round")

    await send("qwen-failure", "fail this request", secondSettings)
    await delay(300)
    expect(done("qwen-failure")?.failed === true &&
      done("qwen-failure")?.payload.includes("error.qianwen_send_network"),
      "发送失败必须在当前 round 内识别网络异常，不能扫描历史文本")

    await send("qwen-stopped", "manual stop test", secondSettings)
    await delay(200)
    const stoppedRound = pendingRound
    setResponse(stoppedRound, "部分回答", false)
    await delay(250)
    stopButton.click()
    setResponse(stoppedRound, "部分回答", true)
    await delay(1200)
    expect(done("qwen-stopped")?.stopped === true,
      "用户点击停止回答后，完成事件必须保留手动停止标记")
    expect(sendCount === 4, "每轮只能点击一次发送按钮")
    result.textContent = "通过"
  })().catch((error) => {
    result.textContent = error.stack || error.message
  })
</script>`)
  })

  server.listen(0, "127.0.0.1")
  await once(server, "listening")
  const { stdout, stderr } = await promisify(execFile)(
    chromePath,
    [
      "--headless=new",
      "--disable-gpu",
      "--no-first-run",
      "--disable-background-networking",
      "--disable-dev-shm-usage",
      "--no-sandbox",
      "--disable-setuid-sandbox",
      "--allow-insecure-localhost",
      "--user-data-dir=" + join(root, "profile"),
      "--dump-dom",
      "--virtual-time-budget=22000",
      "http://127.0.0.1:" + server.address().port + "/"
    ],
    { windowsHide: true, timeout: 45000 }
  )
  const resultStart = stdout.indexOf('<output id="result">')
  const resultEnd = stdout.indexOf("</output>", resultStart)
  const result =
    resultStart >= 0 && resultEnd > resultStart
      ? stdout
          .slice(resultStart + '<output id="result">'.length, resultEnd)
          .trim()
      : ""
  assert.equal(
    result,
    "通过",
    "result=" +
      result +
      "；stderr=" +
      stderr.slice(-1800) +
      "；stdout-head=" +
      stdout.slice(0, 1800) +
      "；stdout-tail=" +
      stdout.slice(-1800)
  )
  console.log(
    "智枢千问适配验证通过：模型/模式、访客登录、Slate 输入、重复问题、完成态、失败态和手动停止"
  )
} finally {
  server.close()
  const resolved = await realpath(root)
  assert.equal(dirname(resolved).toLowerCase(), temp.toLowerCase())
  assert.match(basename(resolved), /^zhishu-qianwen-/)
  await rm(resolved, {
    recursive: true,
    force: true,
    maxRetries: 10,
    retryDelay: 200
  })
}
