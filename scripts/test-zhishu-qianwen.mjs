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
  <div id="model" type="button" aria-haspopup="dialog" aria-expanded="false">Qwen-快速</div>
  <div role="tablist" aria-label="对话模式">
    <button role="tab" aria-selected="true">快速</button>
    <button role="tab" aria-selected="false">千问Go!</button>
  </div>
  <button id="thinking" aria-pressed="false">思考研究</button>
</header>
<nav>
  <button aria-pressed="false">千问Go!工作</button>
  <button aria-pressed="false">AI生视频</button>
  <button id="ppt-tool" aria-pressed="false">PPT创作</button>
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
  <div role="textbox" aria-multiline="true" contenteditable="true" data-slate-editor="true" data-slate-node="value" data-placeholder="向千问提问"></div>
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
  let editor = $('[role="textbox"]')
  const sendButton = $("#send")
  const stopButton = $("#stop")
  const messages = $("#messages")
  const modelButton = $("#model")
  let posted = []
  let sendCount = 0
  let pendingRound
  const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
  const until = async (predicate, timeout = 5000) => {
    const startedAt = Date.now()
    while (!predicate()) {
      if (Date.now() - startedAt > timeout) throw Error("等待发送按钮可用超时")
      await delay(50)
    }
  }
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
  // 千问真实页面：发送瞬间从 / 跳到 /chat/<id>，输入框随文档重挂载。
  const navigated = (id) => events.some((event) =>
    event.action === "PROVIDER_REQUEST_STATE" &&
    event.requestId === id &&
    event.payload.state === "submission_pending"
  )
  const simulateChatRoute = () => {
    history.replaceState({}, "", "/chat/test-chat-id")
    // 模拟 SPA 重挂载：编辑器换成新的空节点，旧节点脱离文档。
    const fresh = document.createElement("div")
    fresh.setAttribute("role", "textbox")
    fresh.setAttribute("aria-multiline", "true")
    fresh.setAttribute("contenteditable", "true")
    fresh.setAttribute("data-slate-editor", "true")
    fresh.setAttribute("data-slate-node", "value")
    fresh.setAttribute("data-placeholder", "向千问提问")
    fresh.id = "editor"
    editor.replaceWith(fresh)
    editor = fresh
    bindEditor()
    renderPlaceholder()
  }
  const selectedModel = () => modelButton.textContent.trim()

  modelButton.addEventListener("click", () => {
    if ($("#model-options")) return
    // 复刻千问当前结构：radix dialog + 无 ARIA 角色的可点击 div 选项。
    const wrapper = document.createElement("div")
    wrapper.id = "model-options"
    wrapper.setAttribute("data-radix-popper-content-wrapper", "")
    const dialog = document.createElement("div")
    dialog.setAttribute("role", "dialog")
    dialog.innerHTML = "<header>模型</header>"
    for (const [model, description] of [
      ["Qwen-快速", "综合AI助手，全面回答工作、学习、生活各类问题"],
      ["Qwen3.7-Max", "擅长代码编写，处理复杂任务"]
    ]) {
      const option = document.createElement("div")
      option.className = "cursor-pointer rounded-8 px-3"
      option.textContent = model + description
      option.addEventListener("click", () => {
        modelButton.textContent = model
        modelButton.setAttribute("aria-expanded", "false")
        wrapper.remove()
      })
      dialog.append(option)
    }
    wrapper.append(dialog)
    modelButton.after(wrapper)
    modelButton.setAttribute("aria-expanded", "true")
  })

  all('[role="tab"]').forEach((tab) => tab.addEventListener("click", () => {
    all('[role="tab"]').forEach((item) => item.setAttribute("aria-selected", String(item === tab)))
  }))
  all('button[aria-pressed]').forEach((button) => button.addEventListener("click", () => {
    // 实测：Qwen3.7-Max 下「思考研究」点击后 aria-pressed 仍是 false。
    if (button.id === "thinking" && selectedModel() === "Qwen3.7-Max") return
    button.setAttribute("aria-pressed", String(button.getAttribute("aria-pressed") !== "true"))
  }))

  const renderSlate = (value) => {
    // 千问真实页面：有内容后 Slate 会移除 data-placeholder，只保留 data-slate-editor。
    editor.removeAttribute("data-placeholder")
    editor.replaceChildren(...value.split("\n").map((line) => {
      const paragraph = document.createElement("p")
      paragraph.setAttribute("data-slate-node", "element")
      const textNode = document.createElement("span")
      textNode.setAttribute("data-slate-node", "text")
      const leaf = document.createElement("span")
      leaf.setAttribute("data-slate-leaf", "true")
      if (line) {
        const string = document.createElement("span")
        string.setAttribute("data-slate-string", "true")
        string.textContent = line
        leaf.append(string)
      } else {
        leaf.append(document.createElement("br"))
      }
      textNode.append(leaf)
      paragraph.append(textNode)
      return paragraph
    }))
  }
  const renderPlaceholder = () => {
    editor.setAttribute("data-placeholder", "向千问提问")
    editor.replaceChildren()
    const paragraph = document.createElement("p")
    paragraph.setAttribute("data-slate-node", "element")
    const textNode = document.createElement("span")
    textNode.setAttribute("data-slate-node", "text")
    const leaf = document.createElement("span")
    leaf.setAttribute("data-slate-leaf", "true")
    const placeholder = document.createElement("span")
    placeholder.setAttribute("data-slate-placeholder", "true")
    placeholder.textContent = "向千问提问"
    leaf.append(placeholder)
    textNode.append(leaf)
    paragraph.append(textNode)
    editor.append(paragraph)
  }
  renderPlaceholder()
  function bindEditor() {
    editor.addEventListener("beforeinput", (event) => {
      if (event.inputType !== "insertText" || typeof event.data !== "string") return
      event.preventDefault()
      const value = event.data
      // 模拟 Slate 的异步提交：beforeinput 之后约 1.2s 才渲染出 data-slate-string。
      setTimeout(() => {
        renderSlate(value)
        editor.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: value }))
      }, 1200)
    })
    editor.addEventListener("paste", (event) => {
      const text = event.clipboardData?.getData("text/plain") || ""
      if (!text) return
      event.preventDefault()
      renderSlate(text)
      editor.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "insertText", data: text }))
    })
    editor.addEventListener("input", () => {
      const draft = editor.textContent || ""
      if (!draft.trim()) {
        renderPlaceholder()
        sendButton.disabled = true
        return
      }
      // 千问真实页面：输入写入后 Send 仍 disabled 约 1s，等 React/Slate 提交后才可用。
      setTimeout(() => {
        if (editor.textContent.trim()) sendButton.disabled = false
      }, 1000)
    })
  }
  bindEditor()
  sendButton.addEventListener("click", () => {
    sendCount++
    const prompt = editor.innerText
    posted.push(prompt)
    // 首次发送会从 / 跳到 /chat/<id>，编辑器随文档重挂载，旧节点不再可读。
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
    if (!location.pathname.startsWith("/chat/")) simulateChatRoute()
    else {
      editor.replaceChildren()
      editor.dispatchEvent(new InputEvent("input", { bubbles: true, inputType: "deleteContentBackward" }))
      sendButton.disabled = true
    }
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
    await until(() => sendCount === 1)
    expect(selectedModel() === "Qwen3.7-Max", "发送前应切换到 Qwen3.7-Max")
    expect($('[role="tab"][aria-selected="true"]').textContent.trim() === "快速",
      "千问 Go 暂不接入时应保持快速对话模式")
    // Max 不支持思考研究，按 qianwenSupportsThinking 跳过；后续用快速验证开关。
    expect($("#thinking").getAttribute("aria-pressed") === "false",
      "Qwen3.7-Max 不支持思考研究时不能把开关打开")
    expect(!all('nav button[aria-pressed="true"]').length,
      "旧设置中的代码工具模式不应生效")
    expect(sendCount === 1 && posted[0].includes("保留 Markdown"),
      "Slate 输入应先触发清空输入事件，再写入并提交完整文本")
    expect(accepted("qwen-first"), "新增 question round 和 answer placeholder 应确认本轮提交")
    expect(navigated("qwen-first"), "点击发送后应先上报 submission_pending，再等待提交确认")
    expect(location.pathname.startsWith("/chat/"), "首次发送应进入 /chat/<id> 会话路由")

    setResponse(pendingRound, "第一轮回答正文", false)
    await delay(450)
    expect(chunks("qwen-first").some((event) => event.payload.includes("第一轮回答正文")),
      "应从本轮 answer-common-card 提取流式正文")
    expect(!done("qwen-first"), "正文未具备 qk-markdown-complete 时不能提前判定完成")
    setResponse(pendingRound, "第一轮回答正文", true)
    await delay(1200)
    expect(done("qwen-first")?.payload === "第一轮回答正文",
      "必须等待 qk-markdown-complete 和叶子 complete 后才完成")

    $("#ppt-tool").click()
    const secondSettings = {
      model: "Qwen-快速",
      conversationMode: "quick",
      thinkingResearch: true
    }
    await send("qwen-second", firstPrompt, { ...secondSettings, toolMode: "none" })
    await until(() => sendCount === 2)
    expect(selectedModel() === "Qwen-快速", "重复问题发送前应恢复所选模型")
    expect($('[role="tab"][aria-selected="true"]').textContent.trim() === "快速",
      "重复问题发送前应切回快速对话模式")
    expect($("#thinking").getAttribute("aria-pressed") === "true",
      "Qwen-快速 发送前应打开思考研究")
    expect($("#ppt-tool").getAttribute("aria-pressed") === "true",
      "兼容字段不能关闭用户在千问网页选中的工具")
    const secondRound = pendingRound
    setResponse(secondRound, "第二轮回答", true)
    await delay(1100)
    expect(done("qwen-second")?.payload === "第二轮回答",
      "相同文本的第二次提问必须绑定最后一个 chat-round")

    await send("qwen-failure", "fail this request", secondSettings)
    await until(() => sendCount === 3)
    await delay(300)
    expect(done("qwen-failure")?.failed === true &&
      done("qwen-failure")?.payload.includes("error.qianwen_send_network"),
      "发送失败必须在当前 round 内识别网络异常，不能扫描历史文本")

    await send("qwen-stopped", "manual stop test", secondSettings)
    await until(() => sendCount === 4)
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

    // 回归：编辑器里残留旧的 data-slate-string（文本与目标不一致）时，
    // 不能因为「存在 data-slate-string」就判定写入成功，必须真的把新文本写进去。
    // 千问真实页面在草稿恢复、撤销、页面复用等场景会出现残留节点。
    renderSlate("残留的旧草稿")
    sendButton.disabled = false
    const residuePrompt = "残留节点后应写入新问题"
    await send("qwen-residue", residuePrompt, { ...secondSettings, toolMode: "none" })
    await until(() => sendCount === 5)
    expect(posted.at(-1) === residuePrompt,
      "编辑器残留 data-slate-string 时必须真正替换为本次问题，不能直接判定写入成功")
    expect(accepted("qwen-residue"), "残留节点场景也应正常确认本轮提交")
    setResponse(pendingRound, "残留场景回答", true)
    await delay(1100)
    expect(done("qwen-residue")?.payload === "残留场景回答",
      "残留节点场景应正常完成本轮")

    // Qwen3.7-Max 不支持思考研究：请求里即使带 thinkingResearch=true，
    // 也必须跳过该设置照常发送，不能报 error.qianwen_mode_unconfirmed。
    const maxThinkingPrompt = "Max 不支持思考研究时也要能发送"
    await send("qwen-max-thinking", maxThinkingPrompt, {
      model: "Qwen3.7-Max",
      conversationMode: "quick",
      thinkingResearch: true
    })
    await until(() => sendCount === 6)
    expect(selectedModel() === "Qwen3.7-Max", "Max 请求应切到 Qwen3.7-Max")
    expect(posted.at(-1) === maxThinkingPrompt,
      "Max 不支持思考研究时不得因设置未生效而中止发送")
    expect(!done("qwen-max-thinking"),
      "不能以 error.qianwen_mode_unconfirmed 结束: " +
        JSON.stringify(done("qwen-max-thinking")))
    setResponse(pendingRound, "Max 回答", true)
    await delay(1100)
    expect(done("qwen-max-thinking")?.payload === "Max 回答",
      "Max 跳过思考研究后应正常完成本轮")

    // 风控人机验证：出现验证层时必须立刻停手并给出明确原因，
    // 不能继续点击发送、也不能退化成含糊的「等待超时」。
    const captcha = document.createElement("div")
    captcha.id = "baxia-dialog-content"
    captcha.textContent = "请按住滑块，拖动到最右边"
    captcha.style.cssText = "position:fixed;inset:0;width:300px;height:200px;background:#fff"
    document.body.append(captcha)
    const beforeCaptcha = sendCount
    await send("qwen-verify", "出现人机验证时不应继续发送", {
      model: "Qwen-快速",
      conversationMode: "quick",
      thinkingResearch: false
    })
    await until(() => done("qwen-verify"), 6000)
    const verifyFailure = done("qwen-verify")
    expect(verifyFailure?.failed === true &&
      String(verifyFailure.payload).includes("error.human_verification_required"),
      "出现人机验证时应以 human_verification_required 结束: " +
        JSON.stringify(verifyFailure))
    expect(sendCount === beforeCaptcha,
      "出现人机验证时不得点击发送按钮")
    captcha.remove()
    await delay(200)

    result.textContent = "通过"
  })().catch((error) => {
    result.textContent =
      (error.stack || error.message) +
      " | EVENTS=" + JSON.stringify(events.slice(-12)) +
      " | EDITOR=" + JSON.stringify({
        text: document.querySelector('[role="textbox"]')?.textContent,
        sendDisabled: document.querySelector("#send")?.disabled
      })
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
