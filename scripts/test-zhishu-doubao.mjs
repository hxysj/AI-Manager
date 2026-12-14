import assert from "node:assert/strict"
import { execFile } from "node:child_process"
import { once } from "node:events"
import { mkdtemp, readFile, realpath, rm, writeFile } from "node:fs/promises"
import { createServer } from "node:http"
import { tmpdir } from "node:os"
import { basename, dirname, join } from "node:path"
import { promisify } from "node:util"
import { build } from "esbuild"

const temp = await realpath(tmpdir())
const root = await mkdtemp(join(temp, "zhishu-doubao-"))
const executable =
  process.env.CHROME_PATH ||
  "C:/Program Files/Google/Chrome/Application/chrome.exe"
const server = createServer(async (request, response) => {
  const script = request.url === "/adapter.js"
  response.setHeader(
    "content-type",
    script ? "text/javascript" : "text/html; charset=utf-8"
  )
  response.end(await readFile(join(root, script ? "adapter.js" : "index.html")))
})

try {
  const { outputFiles } = await build({
    entryPoints: ["extensions/zhishu/adapter-source/src/content/doubao.ts"],
    bundle: true,
    platform: "browser",
    format: "iife",
    target: "chrome116",
    write: false
  })
  await writeFile(join(root, "adapter.js"), outputFiles[0].contents)
  const html = join(root, "index.html")
  await writeFile(
    html,
    `<!doctype html><meta charset="utf-8">
    <style>
      #input-engine-container{position:relative;width:420px;height:90px}
      #input-engine-container textarea,#input-engine-container .ProseMirror{position:absolute;inset:0;width:100%;height:100%;margin:0}
      #input-engine-container .ProseMirror{z-index:0}
      #input-engine-container textarea{z-index:1}
      body.model-menu-open{pointer-events:none}
      #model-menu{pointer-events:auto}
    </style>
    <nav><button aria-haspopup="menu"><img width="24" height="24" data-testid="chat_header_avatar_button"></button></nav>
    <main data-testid="message-list"></main>
    <div id="input-engine-container">
      <textarea data-testid="chat_input_input"></textarea>
      <div class="tiptap ProseMirror" contenteditable="true">原有草稿</div>
      <button type="button" data-testid="chat_input_action_mode">对话</button>
      <div id="model-trigger" data-valid-btn="model-select-action-btn" aria-haspopup="menu" aria-expanded="false">
        <button type="button" data-testid="chat_input_action_model">快速</button>
      </div>
      <div class="guidance-input-actions"><button id="flow-end-msg-send" data-testid="chat_input_send_button" hidden>提交</button></div>
    </div>
    <div id="zero-size-menu" role="menu" style="width:0;height:0;overflow:hidden" hidden>
      <div role="menuitem">快速</div>
    </div>
    <div id="model-menu" role="menu" hidden>
      <div role="menuitem" data-model-selected="true" data-mode-label="快速">豆包 快速</div>
      <div role="menuitem" class="active:bg-fixture" data-model-selected="false" data-mode-label="专家">豆包 专家</div>
    </div>
    <button id="edit-send">发送</button>
    <output id="result"></output>
    <script>
      let listener
      const events = []
      window.chrome.runtime = {
        id: "fixture",
        onMessage: { addListener(callback) { listener = callback } },
        sendMessage(event) { events.push(event); return Promise.resolve() }
      }
    </script>
    <script src="/adapter.js"></script>
    <script>
      const $ = (selector) => document.querySelector(selector)
      const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
      const expect = (value, message) => { if (!value) throw Error(message) }
      const status = () => {
        listener({ action: "CHECK_STATUS" }, {}, () => {})
        return events.findLast((event) => event.action === "STATUS_REPORT")?.payload.loggedIn
      }
      const statusReport = () =>
        events.findLast((event) => event.action === "STATUS_REPORT")?.payload
      const statusCapabilities = () => {
        let result
        listener({ action: "CHECK_STATUS" }, {}, (value) => { result = value })
        return result
      }
      const send = (id, text, doubaoMode) => new Promise((resolve) => listener({
        action: "SEND_MESSAGE", provider: "doubao", requestId: id, workflowId: id,
        payload: { text, ...(doubaoMode ? { doubaoMode } : {}) }
      }, {}, resolve))
      const done = (id) => events.find((event) => event.action === "RESPONSE_DONE" && event.requestId === id)
      const snapshot = (id) => {
        let result
        listener({
          action: "QUERY_PROVIDER_REQUEST_STATE", provider: "doubao", requestId: id, workflowId: id
        }, {}, (data) => { result = data })
        return result
      }
      const prompt = "DOUBAO-CHECK\\n\\n  请用中文回答"
      const input = $("textarea")
      const pane = $(".ProseMirror")
      const sendButton = $("#flow-end-msg-send")
      let clicks = 0
      let editClicks = 0
      let submitted
      input.addEventListener("input", () => {
        sendButton.hidden = !(input.value || pane.textContent.trim())
      })
      pane.addEventListener("input", () => {
        sendButton.hidden = !(input.value || pane.textContent.trim())
      })
      pane.addEventListener("paste", (event) => {
        event.preventDefault()
        pane.textContent = event.clipboardData.getData("text/plain")
        pane.dispatchEvent(new Event("input", { bubbles: true }))
      })
      $("#edit-send").addEventListener("click", () => editClicks++)
      sendButton.addEventListener("click", () => {
        clicks++
        submitted = input.value || pane.textContent
        if (input.style.display === "none") pane.textContent = ""
        input.value = ""
        sendButton.hidden = true
      })
      let messageId = 0
      const turn = (type, html) => {
        const id = "doubao-message-" + (++messageId)
        const content = type === "send_message"
          ? '<div data-testid="message_content" data-message-id="' + id + '">' + html + '</div>'
          : html
        return '<div data-testid="union_message"><div data-testid="message-block-container">' +
          '<div data-testid="' + type + '">' + content + '</div></div></div>'
      }
      const modelChip = $('[data-testid="chat_input_action_model"]')
      const modeChip = $('[data-testid="chat_input_action_mode"]')
      const modelTrigger = $("#model-trigger")
      const modelMenu = $("#model-menu")
      const modelItems = Array.from(modelMenu.querySelectorAll('[role="menuitem"]'))
      let modelMenuOpenings = 0
      const setModelMenu = (open) => {
        modelMenu.hidden = !open
        modelTrigger.setAttribute("aria-expanded", String(open))
        if (open) modelTrigger.setAttribute("aria-controls", "model-menu")
        else modelTrigger.removeAttribute("aria-controls")
        document.body.classList.toggle("model-menu-open", open)
      }
      modelTrigger.addEventListener("pointerdown", (event) => {
        if (event.button !== 0) return
        const open = modelMenu.hidden
        setModelMenu(open)
        if (open) modelMenuOpenings++
      })
      modelItems.forEach((item) => item.addEventListener("click", () => {
        modelItems.forEach((entry) => entry.removeAttribute("data-model-selected"))
        item.setAttribute("data-model-selected", "true")
        setModelMenu(false)
        // 豆包会先关闭菜单，再异步刷新输入区模型按钮。
        setTimeout(() => { modelChip.textContent = item.dataset.modeLabel }, 80)
      }))

      ;(async () => {
        expect(status() === true, "收起侧栏的头像和刷新后的 textarea 应判为就绪")
        expect(statusCapabilities()?.supportsDoubaoMode === true, "豆包应声明支持快速/专家模式同步")
        document.body.insertAdjacentHTML("afterbegin",
          '<aside id="offscreen-login" style="position:fixed;left:-1000px"><button aria-label="登录">登录</button></aside>')
        expect(status() === true, "移出视口的登录入口不能覆盖已登录账户")
        $("#offscreen-login").remove()
        $("nav").hidden = true
        document.body.insertAdjacentHTML("afterbegin",
          '<header><button aria-label="登录" title="登录">登录</button></header>')
        expect(status() === false, "可见登录入口应优先")
        $("header").remove()
        // 访客首页的主区入口在登录弹窗关闭后也应被识别。
        const accountNav = $("nav")
        accountNav.remove()
        pane.style.visibility = "visible"
        $("main").insertAdjacentHTML("beforeend",
          '<button data-testid="to_login_button">登录</button>')
        const guestLogin = $('[data-testid="to_login_button"]')
        expect(status() === false, "访客首页的主区登录入口应判为未登录")
        $("main").setAttribute("aria-hidden", "true")
        document.body.insertAdjacentHTML("afterbegin",
          '<div data-slot="dialog-overlay"><div role="dialog" aria-modal="true">登录以解锁更多功能<button role="checkbox" data-testid="login_agreement_check">同意</button></div></div>')
        expect(status() === false && statusReport()?.guestReady !== true,
          "实际登录遮罩打开时应阻止发送")
        $('[data-slot="dialog-overlay"]').remove()
        $("main").removeAttribute("aria-hidden")
        expect(status() === false && statusReport()?.guestReady === true,
          "访客登录入口不应阻止豆包聊天，且应报告访客可用")
        guestLogin.hidden = true
        expect(status() === false && statusReport()?.guestReady === true,
          "隐藏的登录入口不应改变访客聊天能力")
        guestLogin.hidden = false
        guestLogin.style.cssText = "position:fixed;left:-1000px"
        expect(status() === false && statusReport()?.guestReady === true,
          "移出视口的登录入口不应改变访客聊天能力")
        guestLogin.style.cssText = ""

        modeChip.textContent = "云电脑"
        modelChip.innerHTML = "自动<br>高"
        await send("work-mode", prompt, "expert")
        await delay(120)
        expect(done("work-mode")?.payload.includes("error.doubao_requires_conversation") &&
          modelMenuOpenings === 0 && clicks === 0 && !input.value,
          "工作模式应提示先切到对话，且不打开模型菜单或发送")
        modeChip.textContent = "对话"
        modelChip.textContent = "快速"

        const guestSend = await send("guest-send", prompt, "expert")
        await delay(180)
        expect(guestSend?.ok && clicks === 1 && modelChip.textContent === "专家",
          "访客状态应允许发送，并在发送前切换豆包专家模式: " + JSON.stringify({ guestSend, clicks, chip: modelChip.textContent, menuHidden: modelMenu.hidden }))
        listener({ action: "STOP_GENERATION", provider: "doubao", workflowId: "guest-send", requestId: "guest-send" }, {}, () => {})
        clicks = 0
        guestLogin.remove()
        input.style.display = "none"
        pane.style.visibility = "visible"
        expect(statusCapabilities()?.supportsDoubaoMode === true &&
          statusReport()?.guestReady === true,
          "会话页 ProseMirror 应作为访客可用编辑器")
        const richSend = await send("prosemirror-send", prompt, "expert")
        await delay(180)
        expect(richSend?.ok && clicks === 1 && submitted === prompt,
          "会话页应正确检测 ProseMirror 并完成文本注入")
        listener({ action: "STOP_GENERATION", provider: "doubao", workflowId: "prosemirror-send", requestId: "prosemirror-send" }, {}, () => {})
        clicks = 0
        input.style.display = ""
        pane.style.visibility = "hidden"
        pane.textContent = "原有草稿"
        document.body.prepend(accountNav)
        accountNav.hidden = false
        pane.style.visibility = "hidden"
        expect(status() === true, "账户头像恢复后应判为就绪")
        document.body.insertAdjacentHTML("afterbegin",
          '<div data-testid="search-dialog-content">搜索 <input></div>')
        expect(status() === null, "搜索弹窗应暂停适配")
        await send("blocked", prompt)
        await delay(2700)
        expect(done("blocked")?.payload.includes("error.input_not_found") &&
          input.value === "" && clicks === 0, "搜索弹窗期间不应写入或发送")
        $('[data-testid="search-dialog-content"]').remove()
        pane.style.visibility = "visible"
        expect(status() === true, "主富文本恢复后应判为就绪")
        pane.style.visibility = "hidden"

        await send("fresh-same-document", prompt)
        await delay(150)
        // 用户气泡和助手正文可先于正式会话地址出现。
        $("main").insertAdjacentHTML("beforeend",
          turn("send_message", '<div data-testid="message_text_content"><div>DOUBAO-CHECK</div><div>请用中文回答</div></div>') +
          turn("receive_message", '<div data-testid="message_text_content"><div class="render-text-loading">加载中</div></div><div data-testid="message_content"><div class="md-box-root"><div>回复首段</div><p>结构化段落</p><div>DOUBAO-TAIL</div></div></div>'))
        await delay(150)
        const fresh = snapshot("fresh-same-document")
        expect(clicks === 1 && fresh?.submission === "submitted", "地址尚未切换时应确认新增气泡")
        expect(fresh?.response === "回复首段\\n\\n结构化段落\\n\\nDOUBAO-TAIL", "正文混排时应保留首尾")
        history.pushState({}, "", "/chat/local_new-fixture")
        expect(snapshot("fresh-same-document")?.response === fresh.response, "进入 local_* 临时路由后应继续读取原轮")
        history.pushState({}, "", "/chat/new-fixture")
        expect(snapshot("fresh-same-document")?.response === fresh.response, "临时路由切换到正式会话后应继续读取原轮")
        listener({ action: "STOP_GENERATION", provider: "doubao", workflowId: "fresh-same-document", requestId: "fresh-same-document" }, {}, () => {})
        $("main").replaceChildren()
        clicks = 0

        history.pushState({}, "", "/chat")
        await send("fresh-route-remount", prompt)
        await delay(150)
        $("main").insertAdjacentHTML("beforeend",
          '<div data-testid="union_message"><div data-testid="message-block-container">' +
          '<div data-testid="send_message"><div data-testid="message_content">' +
          '<div data-testid="message_text_content"><div>DOUBAO-CHECK</div>' +
          '<div>请用中文回答</div></div>' +
          '</div></div></div></div>' +
          turn("receive_message",
            '<div data-testid="message_text_content" data-streaming="true">首轮重挂回答</div>'))
        await delay(150)
        history.pushState({}, "", "/chat/local-route-remount")
        $("main").firstElementChild.outerHTML =
          '<div data-testid="union_message"><div data-testid="message-block-container">' +
          '<div data-testid="send_message"><div data-testid="message_content" ' +
          'data-message-id="doubao-stable-first-turn">' +
          '<div data-testid="message_text_content"><div>DOUBAO-CHECK</div>' +
          '<div>请用中文回答</div></div></div></div></div></div>'
        history.pushState({}, "", "/chat/formal-route-remount")
        $("main").lastElementChild.querySelector('[data-testid="message_text_content"]')
          .textContent = "正式会话首轮正文"
        await delay(150)
        const remounted = snapshot("fresh-route-remount")
        expect(remounted?.response === "正式会话首轮正文" &&
          remounted.recoveryState === "bound",
          "首轮临时路由节点在正式会话重挂并补充消息 ID 后仍应绑定本轮")
        listener({ action: "STOP_GENERATION", provider: "doubao", workflowId: "fresh-route-remount", requestId: "fresh-route-remount" }, {}, () => {})
        $("main").replaceChildren()
        clicks = 0

        history.pushState({}, "", "/chat/fixture")
        $("main").insertAdjacentHTML("beforeend",
          turn("send_message", '<div data-testid="message_text_content">旧问题</div>') +
          turn("receive_message", '<div data-testid="message_text_content">旧回答</div>'))
        input.value = "待替换草稿"
        $("#zero-size-menu").hidden = false
        await send("ask", prompt, "quick")
        await delay(150)
        expect(clicks === 1 && editClicks === 0 && submitted === prompt &&
          pane.textContent === "原有草稿" && modelChip.textContent === "快速",
          "首页应选择最上层 textarea，且只点主发送按钮一次并应用快速模式")
        // 正文被嵌套块包裹，气泡渲染时只保留一个换行，也不展示缩进。
        $("main").insertAdjacentHTML("beforeend", turn("send_message",
          '<div data-testid="message_text_content"><div><div>DOUBAO-CHECK</div><div>请用中文回答</div></div></div><time>12:00</time>'))
        await delay(150)
        expect(events.some((event) => event.requestId === "ask" &&
          event.action === "PROVIDER_REQUEST_STATE" &&
          event.payload.state === "submission_accepted"), "多行用户气泡未确认提交")
        const bubble = $("main").lastElementChild.querySelector('[data-testid="send_message"]')
        bubble.replaceWith(bubble.cloneNode(true))

        // 网页没有停止键和加载标志，首段仍可在点击四秒后出现。
        await delay(4300)
        expect(!done("ask"), "等待首段期间不应完成")
        $("main").insertAdjacentHTML("beforeend", turn("receive_message",
          '<div class="group/thinking-box-root"><div data-thinking-box="content">' +
          '<div data-thinking-box="title">已完成思考</div>' +
          '<div id="steps" style="content-visibility:hidden"><p>公开步骤一</p><p>公开步骤二</p></div>' +
          '</div></div><div data-testid="message_text_content" data-streaming="true"><div>第一段</div></div>'))
        await delay(4900)
        const firstChunk = events.find((event) =>
          event.requestId === "ask" && event.action === "RESPONSE_CHUNK")
        expect(firstChunk?.payload === "第一段" && firstChunk.responseState === "in_progress",
          "解析未完成时也应直接回传本轮正文")
        expect(!done("ask") && snapshot("ask")?.response === "第一段",
          "专家模式停更近五秒时应保留当前正文并继续等待")
        expect(snapshot("ask")?.thinking === "已完成思考", "折叠后的挂载步骤应被排除")
        $("#steps").style.contentVisibility = "visible"
        expect(snapshot("ask")?.thinking === "已完成思考\\n\\n公开步骤一\\n\\n公开步骤二",
          "展开后的公开步骤应独立读取")
        $("#steps").style.contentVisibility = "hidden"
        expect(snapshot("ask")?.thinking === "已完成思考", "再收起后只保留思考标题")
        const body = $("main").lastElementChild.querySelector('[data-testid="message_text_content"]')
        body.insertAdjacentHTML("beforeend",
          '<div data-testid="message_text_content" id="middle">第二段继续更新</div>' +
          '<div id="removed">网页随后删除的暂存片段</div>' +
          '<div data-testid="source_article"><div>正文中的引用段</div></div>')
        $("main").insertAdjacentHTML("beforeend", turn("receive_message",
          '<div data-testid="message_text_content"><div>正文中的引用段</div>' +
          '<div><span>python</span><pre><code class="language-python">if True:\\n    print("海风")</code></pre></div>' +
          '<div>DOUBAO-END</div><div data-testid="message_action_bar" hidden><button>朗读</button></div></div>') +
          turn("send_message", '<div data-testid="message_text_content">下一轮问题</div>') +
          turn("receive_message", '<div data-testid="message_text_content">下一轮回答</div>'))
        await delay(100)
        $("#removed").remove()
        await delay(4300)
        const current = snapshot("ask")
        expect(!done("ask") && current?.submission === "submitted" &&
          current.response === '第一段\\n\\n第二段继续更新\\n\\n正文中的引用段\\n\\n正文中的引用段\\n\\n\`\`\`python\\nif True:\\n    print("海风")\\n\`\`\`\\n\\nDOUBAO-END',
          "到期复读应保留去重、分轮和网页删减后的正文 " + JSON.stringify(current))
        const savedList = $("main").innerHTML
        $("main").replaceChildren()
        await delay(100)
        expect(snapshot("ask")?.response === current.response &&
          snapshot("ask")?.recoveryState === "awaiting_turn", "节点卸载时应保留快照")
        $("main").innerHTML = savedList
        await delay(100)
        expect(snapshot("ask")?.response === current.response &&
          snapshot("ask")?.recoveryState === "bound", "重挂后应找回原轮次")
        listener({ action: "STOP_GENERATION", provider: "doubao", workflowId: "ask", requestId: "ask" }, {}, () => {})
        const resumed = await new Promise((resolve) => listener({
          action: "RESUME_RESPONSE", provider: "doubao", requestId: "ask", workflowId: "ask",
          payload: { text: prompt, turnLocator: firstChunk.turnLocator, pathname: location.pathname }
        }, {}, resolve))
        expect(resumed.ok && snapshot("ask")?.response === current.response,
          "恢复命令应在已有会话定位同一轮正文")
        const json = '{"position":"方案","evidence":"依据","uncertainty":"待验证","duties":[]}'
        const responses = $("main").querySelectorAll('[data-testid="receive_message"]')
        responses[1].innerHTML = '<div data-testid="message_content"><div></div></div>'
        responses[1].querySelector('[data-testid="message_content"] div').textContent = json
        responses[2].replaceChildren()
        await delay(50)
        expect(snapshot("ask")?.response === json && !done("ask"),
          "普通 div 的 JSON 应作为原始正文回传")
        // 旧版气泡没有正文根标记，仍须保留分派所需的独立标题和表格。
        responses[1].innerHTML = '<div data-testid="message_content">' +
          '<h1>议题说明</h1><p>先检查预算</p><h2>任务分派</h2>' +
          '<table><thead><tr><th>任务编号</th><th>参考任务</th></tr></thead>' +
          '<tbody><tr><td>chair</td><td>critic</td></tr></tbody></table></div>'
        await delay(50)
        expect(snapshot("ask")?.response === '# 议题说明\\n\\n先检查预算\\n\\n## 任务分派\\n\\n' +
          '| 任务编号 | 参考任务 |\\n| --- | --- |\\n| chair | critic |',
          "旧版气泡的 Markdown 标题和表格应完整回传")
        responses[1].innerHTML = '<div data-testid="message_content"><div>直接挂载的纯文本回答</div></div>'
        await delay(100)
        expect(snapshot("ask")?.response === "直接挂载的纯文本回答" && !done("ask"),
          "正文直接挂载在消息容器时也应实时读取")
        responses[2].innerHTML = '<div class="render-text-loading">加载中</div>' +
          '<div data-testid="message_text_content" data-streaming="false">最终正文</div>' +
          '<div data-testid="message_action_bar"><button aria-label="复制">复制</button></div>'
        const stop = document.createElement("div")
        stop.setAttribute("data-testid", "chat_input_local_break_button")
        stop.textContent = "停止"
        $("#input-engine-container").append(stop)
        await delay(4200)
        expect(!done("ask"), "操作栏提前挂载时仍需等待本轮加载结束")
        responses[2].querySelector(".render-text-loading").remove()
        await delay(3900)
        expect(!done("ask"), "data-streaming=false 时仍须等待豆包停止控件消失")
        stop.remove()
        await delay(4200)
        expect(done("ask")?.payload === "直接挂载的纯文本回答\\n\\n最终正文",
          "停止控件消失且正文稳定后应完成本轮")
        expect(clicks === 1 && editClicks === 0, "发生额外发送")

        // 续问时，虚拟列表可卸载历史气泡，只留下本次新增的一问一答。
        await send("virtual-followup", "续问虚拟列表证据")
        await delay(150)
        $("main").innerHTML =
          turn("send_message", '<div data-testid="message_text_content">续问虚拟列表证据</div>') +
          turn("receive_message", '<div data-testid="message_text_content">新一轮可见正文</div>')
        await delay(200)
        expect(clicks === 2 && snapshot("virtual-followup")?.response === "新一轮可见正文",
          "历史 DOM 卸载后应确认唯一的新气泡和正文")
        listener({ action: "STOP_GENERATION", provider: "doubao", workflowId: "virtual-followup", requestId: "virtual-followup" }, {}, () => {})

        $("main").insertAdjacentHTML("beforeend",
          turn("send_message", '<div data-testid="message_text_content">历史末条</div>'))
        await send("ambiguous-followup", "续问虚拟列表证据")
        await delay(150)
        $("main").innerHTML =
          turn("send_message", '<div data-testid="message_text_content">续问虚拟列表证据</div>') +
          turn("receive_message", '<div data-testid="message_text_content">旧轮正文</div>')
        await delay(200)
        expect(clicks === 3 && snapshot("ambiguous-followup")?.submission === "uncertain" &&
          !snapshot("ambiguous-followup")?.response, "旧轮存在同样提示词且历史卸载时应继续等待")
        listener({ action: "STOP_GENERATION", provider: "doubao", workflowId: "ambiguous-followup", requestId: "ambiguous-followup" }, {}, () => {})
        $("#result").textContent = "通过"
      })().catch((error) => { $("#result").textContent = error.message })
    </script>`
  )

  server.listen(0, "127.0.0.1")
  await once(server, "listening")
  const { stdout } = await promisify(execFile)(
    executable,
    [
      "--headless=new",
      "--disable-gpu",
      "--no-first-run",
      "--disable-background-networking",
      `--user-data-dir=${join(root, "profile")}`,
      "--dump-dom",
      "--virtual-time-budget=45000",
      `http://127.0.0.1:${server.address().port}/chat`
    ],
    { windowsHide: true, timeout: 60000 }
  )
  const result = stdout.match(/<output id="result">([^<]*)<\/output>/)?.[1]
  assert.equal(result, "通过", result || "浏览器未返回豆包适配结果")
  console.log(
    "智枢豆包适配验证通过，覆盖登录、弹窗阻断、原生输入框、多行气泡和正文收尾"
  )
} finally {
  server.close()
  const resolved = await realpath(root)
  assert.equal(dirname(resolved).toLowerCase(), temp.toLowerCase())
  assert.match(basename(resolved), /^zhishu-doubao-/)
  await rm(resolved, {
    recursive: true,
    force: true,
    maxRetries: 10,
    retryDelay: 200
  })
}
