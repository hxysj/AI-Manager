import assert from "node:assert/strict"
import { execFile } from "node:child_process"
import { mkdtemp, realpath, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import { basename, dirname, join } from "node:path"
import { pathToFileURL } from "node:url"
import { promisify } from "node:util"
import { build } from "esbuild"

const temp = await realpath(tmpdir())
const root = await mkdtemp(join(temp, "zhishu-doubao-"))
const executable =
  process.env.CHROME_PATH ||
  "C:/Program Files/Google/Chrome/Application/chrome.exe"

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
    <nav hidden><button aria-haspopup="menu"><img data-testid="chat_header_avatar_button"></button></nav>
    <main data-testid="message-list"></main>
    <div id="input-engine-container">
      <textarea data-testid="chat_input_input"></textarea>
      <div class="tiptap ProseMirror" contenteditable="true" style="visibility:hidden">原有草稿</div>
      <div class="guidance-input-actions"><button id="flow-end-msg-send" hidden>提交</button></div>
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
    <script src="adapter.js"></script>
    <script>
      const $ = (selector) => document.querySelector(selector)
      const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
      const expect = (value, message) => { if (!value) throw Error(message) }
      const status = () => {
        listener({ action: "CHECK_STATUS" }, {}, () => {})
        return events.findLast((event) => event.action === "STATUS_REPORT")?.payload.loggedIn
      }
      const send = (id, text) => new Promise((resolve) => listener({
        action: "SEND_MESSAGE", provider: "doubao", requestId: id, workflowId: id,
        payload: { text }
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
      const sendButton = $("#flow-end-msg-send")
      let clicks = 0
      let editClicks = 0
      let submitted
      input.addEventListener("input", () => { sendButton.hidden = !input.value })
      $("#edit-send").addEventListener("click", () => editClicks++)
      sendButton.addEventListener("click", () => {
        clicks++
        submitted = input.value
        input.value = ""
        sendButton.hidden = true
      })
      const turn = (type, html) =>
        '<div data-testid="union_message"><div data-testid="message-block-container">' +
        '<div data-testid="' + type + '">' + html + '</div></div></div>'

      ;(async () => {
        expect(status() === true, "收起侧栏的头像和刷新后的 textarea 应判为就绪")
        document.body.insertAdjacentHTML("afterbegin",
          '<aside id="offscreen-login" style="position:fixed;left:-1000px"><button aria-label="登录">登录</button></aside>')
        expect(status() === true, "移出视口的登录入口不能覆盖已登录账户")
        $("#offscreen-login").remove()
        document.body.insertAdjacentHTML("afterbegin",
          '<header><button aria-label="登录" title="登录">登录</button></header>')
        expect(status() === false, "可见登录入口应优先")
        $("header").remove()
        // 访客首页的主区入口在登录弹窗关闭后也应被识别。
        const accountNav = $("nav")
        const pane = $(".ProseMirror")
        accountNav.remove()
        pane.style.visibility = "visible"
        $("main").insertAdjacentHTML("beforeend",
          '<button data-testid="to_login_button">登录</button>')
        const guestLogin = $('[data-testid="to_login_button"]')
        expect(status() === false, "访客首页的主区登录入口应判为未登录")
        $("main").setAttribute("aria-hidden", "true")
        document.body.insertAdjacentHTML("afterbegin",
          '<div role="dialog">登录以解锁更多功能<button role="checkbox" data-testid="login_agreement_check">同意</button></div>')
        expect(status() === false, "访客登录弹窗打开时应判为未登录")
        $('[role="dialog"]').remove()
        $("main").removeAttribute("aria-hidden")
        expect(status() === false, "关闭登录弹窗后仍应识别主区登录入口")
        guestLogin.hidden = true
        expect(status() === null, "隐藏的主区登录入口应被排除")
        guestLogin.hidden = false
        guestLogin.style.cssText = "position:fixed;left:-1000px"
        expect(status() === null, "移出视口的主区登录入口应被排除")
        guestLogin.remove()
        document.body.prepend(accountNav)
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

        input.value = "待替换草稿"
        await send("ask", prompt)
        await delay(150)
        expect(clicks === 1 && editClicks === 0 && submitted === prompt &&
          pane.textContent === "原有草稿",
          "textarea 回读文本应完全一致，且只点主发送按钮一次")
        // 正文被嵌套块包裹，气泡渲染时只保留一个换行，也不展示缩进。
        $("main").insertAdjacentHTML("beforeend", turn("send_message",
          '<div data-testid="message_text_content"><div><div>DOUBAO-CHECK</div><div>请用中文回答</div></div></div><time>12:00</time>'))
        await delay(150)
        expect(events.some((event) => event.requestId === "ask" &&
          event.action === "PROVIDER_REQUEST_STATE" &&
          event.payload.state === "submission_accepted"), "多行用户气泡未确认提交")
        const bubble = $('[data-testid="send_message"]')
        bubble.replaceWith(bubble.cloneNode(true))

        // 网页没有停止键和加载标志，首段仍可在点击四秒后出现。
        await delay(4300)
        expect(!done("ask"), "等待首段期间不应完成")
        $("main").insertAdjacentHTML("beforeend", turn("receive_message",
          '<div class="group/thinking-box-root"><div data-thinking-box="content">' +
          '<div data-thinking-box="title">已完成思考</div>' +
          '<div id="steps" style="content-visibility:hidden"><p>公开步骤一</p><p>公开步骤二</p></div>' +
          '</div></div><div data-testid="message_text_content"><div>第一段</div></div>'))
        await delay(4900)
        expect(!done("ask") && snapshot("ask")?.response === "第一段",
          "专家模式停更近五秒时应保留当前正文并继续等待")
        expect(snapshot("ask")?.thinking === "已完成思考", "折叠后的挂载步骤应被排除")
        $("#steps").style.contentVisibility = "visible"
        expect(snapshot("ask")?.thinking === "已完成思考\\n\\n公开步骤一\\n\\n公开步骤二",
          "展开后的公开步骤应独立读取")
        $("#steps").style.contentVisibility = "hidden"
        expect(snapshot("ask")?.thinking === "已完成思考", "再收起后只保留思考标题")
        const body = $('[data-testid="receive_message"] [data-testid="message_text_content"]')
        body.insertAdjacentHTML("beforeend",
          '<div data-testid="message_text_content" id="middle">第二段继续更新</div>' +
          '<div id="removed">网页随后删除的暂存片段</div>' +
          '<div data-testid="source_article"><div>正文中的引用段</div></div>')
        $("main").insertAdjacentHTML("beforeend", turn("receive_message",
          '<div data-testid="message_text_content"><div>正文中的引用段</div>' +
          '<div><span>python</span><pre><code class="language-python">if True:\\n    print("海风")</code></pre></div>' +
          '<div>DOUBAO-END</div><div data-testid="message_action_bar"><button>朗读</button></div></div>') +
          turn("send_message", '<div data-testid="message_text_content">下一轮问题</div>') +
          turn("receive_message", '<div data-testid="message_text_content">下一轮回答</div>'))
        await delay(100)
        $("#removed").remove()
        await delay(4300)
        const current = snapshot("ask")
        expect(!done("ask") && current?.submission === "submitted" &&
          current.response === '第一段\\n\\n第二段继续更新\\n\\n正文中的引用段\\n\\n正文中的引用段\\n\\n\`\`\`python\\nif True:\\n    print("海风")\\n\`\`\`\\n\\nDOUBAO-END',
          "到期复读应保留去重、分轮和网页删减后的正文 " + JSON.stringify(current))
        expect(clicks === 1 && editClicks === 0, "发生额外发送")
        $("#result").textContent = "通过"
      })().catch((error) => { $("#result").textContent = error.message })
    </script>`
  )

  const { stdout } = await promisify(execFile)(
    executable,
    [
      "--headless=new",
      "--disable-gpu",
      "--no-first-run",
      "--disable-background-networking",
      `--user-data-dir=${join(root, "profile")}`,
      "--dump-dom",
      "--virtual-time-budget=19000",
      pathToFileURL(html).href
    ],
    { windowsHide: true, timeout: 45000 }
  )
  const result = stdout.match(/<output id="result">([^<]*)<\/output>/)?.[1]
  assert.equal(result, "通过", result || "浏览器未返回豆包适配结果")
  console.log(
    "智枢豆包适配验证通过，覆盖登录、弹窗阻断、原生输入框、多行气泡和正文收尾"
  )
} finally {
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
