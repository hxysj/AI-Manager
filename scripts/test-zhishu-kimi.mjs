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
const root = await mkdtemp(join(temp, "zhishu-kimi-"))
const chromePath =
  process.env.CHROME_PATH ||
  "C:/Program Files/Google/Chrome/Application/chrome.exe"
const server = createServer()

try {
  const { outputFiles } = await build({
    entryPoints: ["extensions/zhishu/adapter-source/src/content/kimi.ts"],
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
    response.end(`<!doctype html><meta charset="utf-8">
        <style>.chat-input-editor { min-height: 42px; white-space: pre-wrap; border: solid 1px }</style>
        <aside><div class="user-info-container user-area__main" aria-haspopup="menu" hidden>
          <div class="user-info"><button class="user-profile-trigger">账户</button></div>
        </div></aside>
        <div class="header-right"><button class="login-button">登录</button></div>
        <div class="chat-content-list"></div>
        <div class="chat-editor-content">
          <div class="chat-input-editor" contenteditable="true"><p><br></p></div>
          <div class="send-button-container disabled"><svg class="send-icon" name="Send" width="20" height="20"></svg></div>
        </div>
        <span class="mic-button__stop">语音</span>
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
          const expect = (value, message) => { if (!value) throw Error(message) }
          const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
          const status = () => {
            listener({ action: "CHECK_STATUS" }, {}, () => {})
            return events.findLast((event) => event.action === "STATUS_REPORT")?.payload.loggedIn
          }
          const send = (id, text) => new Promise((resolve) => listener({
            action: "SEND_MESSAGE", provider: "kimi", requestId: id, workflowId: id,
            payload: { text, pathname: location.pathname, requireEmptyThread: location.pathname === "/" }
          }, {}, resolve))
          const accepted = (id) => events.some((event) => event.action === "PROVIDER_REQUEST_STATE" &&
            event.requestId === id && event.payload.state === "submission_accepted")
          const done = (id) => events.find((event) => event.action === "RESPONSE_DONE" && event.requestId === id)
          const chunk = (id, text) => events.find((event) => event.action === "RESPONSE_CHUNK" &&
            event.requestId === id && event.workflowId === id && event.payload.includes(text))
          const prompt = '中文回读\\n\\n  "引号"与 **Markdown**'
          const list = $(".chat-content-list")
          const editor = $(".chat-input-editor")
          let clicks = 0
          let posted
          const setAction = (state) => { $(".send-button-container").className = "send-button-container " + state }
          editor.addEventListener("input", () => {
            const draft = editor.textContent
            // 模拟实测收到 input 后的 Lexical 段落渲染。
            editor.replaceChildren(...draft.split("\\n").map((line) => {
              const paragraph = document.createElement("p")
              if (line) {
                const span = document.createElement("span")
                span.textContent = line
                paragraph.append(span)
              } else paragraph.append(document.createElement("br"))
              return paragraph
            }))
            setAction(draft.trim() ? "" : "disabled")
          })
          $(".send-button-container").addEventListener("click", () => {
            clicks++
            posted = Array.from(editor.children, (block) => block.textContent).join("\\n")
            editor.replaceChildren()
            setAction("loading")
            if (location.pathname === "/")
              history.pushState({}, "", "/chat/fixture?chat_enter_method=new_chat")
          })
          const appendTurn = () => {
            list.insertAdjacentHTML("beforeend",
              '<div class="chat-content-item-user"><div class="user-content__text" style="white-space:pre-wrap"></div></div>' +
              '<div class="chat-content-item-assistant"><div class="thinking-container">' +
              '<div class="toolcall-title-container is-thinking-title is-running" aria-expanded="false">思考中</div>' +
              '<div class="process-resize-host toolcall-content"><div class="markdown"><p>本轮公开思考</p></div></div></div>' +
              '<div class="segment-assistant"><div class="segment-content-box"><div class="toolcall-rollup__tail-in">' +
              '<div class="markdown-container"><div class="markdown"><p>本轮说明</p></div></div></div></div></div>' +
              '<button aria-label="复制">复制</button></div>')
            const userRow = list.lastElementChild.previousElementSibling
            userRow.querySelector(".user-content__text").textContent = prompt
            setAction("stop")
            return userRow
          }

          ;(async () => {
            const account = $(".user-info-container")
            account.remove()
            expect(status() === false, "访客主编辑器存在时仍应提示登录")
            $(".login-button").remove()
            expect(status() === null, "初始化应为检查中")
            document.body.insertAdjacentHTML("beforeend",
              '<div class="login-modal-next-mask"><div class="login-desktop-cn">登录弹窗</div></div>')
            expect(status() === false, "无 dialog 角色的登录弹窗应被识别")
            $(".login-modal-next-mask").remove()
            $("aside").append(account)
            account.hidden = false
            expect(status() === true, "侧栏展开时应识别新版包裹层内的账户按钮")
            account.hidden = true
            expect(status() === true, "侧栏收起时空白聊天页应保持就绪")
            $(".header-right").insertAdjacentHTML("afterbegin", '<button class="login-button">登录</button>')
            expect(status() === null, "账户与访客入口同时出现时应继续检查")
            $(".login-button").remove()
            history.pushState({}, "", "/chat/history")
            expect(status() === null, "历史搜索页不应被识别为聊天页")
            history.pushState({}, "", "/chat/unmounted?chat_enter_method=history")
            expect(status() === null, "历史消息尚未挂载时应继续检查")
            history.pushState({}, "", "/?chat_enter_method=new_chat")
            editor.textContent = "待替换草稿"
            await send("first", prompt)
            await delay(200)
            expect(clicks === 1 && posted.replaceAll("\\u00a0", " ") === prompt,
              "多行草稿应替换后发送一次 " + JSON.stringify({
                error: done("first")?.payload, posted, current: editor.innerText, html: editor.innerHTML
              }))
            expect(!accepted("first"), "首发仅切路由不能确认提交")
            appendTurn()
            list.lastElementChild.querySelector(".toolcall-rollup__tail-in .markdown p").textContent = ""
            await delay(200)
            expect(accepted("first"), "新气泡应在获得 ID 前就能确认提交")
            // 首发先出现临时路径，随后以正式 ID 重挂载用户行和助手行。
            history.replaceState({}, "", "/chat/official")
            list.innerHTML = list.innerHTML
            list.firstElementChild.dataset.conversationTurnId = "first"
            const replyTail = list.lastElementChild.querySelector(".toolcall-rollup__tail-in")
            replyTail.classList.remove("toolcall-rollup__tail-in")
            replyTail.querySelector(".markdown p").textContent = "正式路径正文"
            replyTail.insertAdjacentHTML("beforebegin",
              '<div class="toolcall-content"><div class="markdown-container"><div class="markdown">工具过程</div></div></div>' +
              '<div class="toolcall-rollup__tail-in"><div class="markdown-container"><div class="markdown" style="min-height:10px"></div></div></div>')
            await delay(600)
            const firstChunk = chunk("first", "正式路径正文")
            expect(firstChunk?.pageUrl.endsWith("/chat/official") &&
              firstChunk.payload === "正式路径正文", "正文可直接挂载在回答区，工具过程应排除")
            await delay(4200)
            expect(!done("first"), "复制可用而停止态仍在时应等待")
            const firstAnswer = list.lastElementChild
            firstAnswer.querySelector(".is-running").classList.remove("is-running")
            setAction("disabled")
            await delay(3950)
            expect(!done("first"), "恢复空闲后应等待满四秒")
            await delay(100)
            expect(done("first")?.payload === "正式路径正文" &&
              done("first")?.workflowId === "first" &&
              done("first")?.pageUrl.endsWith("/chat/official") &&
              done("first")?.thinking === "本轮公开思考", "同一首发请求应从正式路径传回正文和思考")
            history.pushState({}, "", "/chat/official?chat_enter_method=history")
            expect(status() === true, "返回已挂载消息的历史会话后应恢复就绪")

            await send("second", prompt)
            await delay(200)
            list.firstElementChild.replaceWith(list.firstElementChild.cloneNode(true))
            await delay(100)
            expect(!accepted("second"), "同文旧气泡重挂载不能确认提交")
            const second = appendTurn()
            second.dataset.archerId = "second-optimistic"
            await delay(200)
            expect(accepted("second"), "同文续发应先绑定临时用户行")
            const formal = second.cloneNode(true)
            formal.dataset.archerId = "second-message"
            formal.dataset.conversationTurnId = "second"
            const duplicate = formal.cloneNode(true)
            duplicate.dataset.archerId = "duplicate-message"
            duplicate.dataset.conversationTurnId = "duplicate"
            second.replaceWith(formal, duplicate)
            const secondAnswer = list.lastElementChild
            secondAnswer.insertAdjacentHTML("afterbegin",
              '<div class="toolcall-title-container default is-running">联网搜索</div>' +
              '<div class="markdown"><p class="last-node">联网过程 Markdown</p></div>')
            secondAnswer.querySelector(".markdown").innerHTML =
              '<p class="last-node">联网过程 Markdown</p>'
            const finalMarkdown = secondAnswer.querySelector(".toolcall-rollup__tail-in .markdown")
            const longText = "续发正文。".repeat(300)
            finalMarkdown.innerHTML =
              '<p>第二轮说明 <code>value</code></p><p>' + longText + '</p>' +
              '<ul><li>甲</li><li>乙</li></ul>' +
              '<table><thead><tr><th>项目</th><th>值</th></tr></thead>' +
              '<tbody><tr><td>甲</td><td>1</td></tr><tr><td>乙</td><td>2</td></tr></tbody></table>' +
              '<div><span>JavaScript</span><pre><code class="language-javascript">console.log("weather");\\nconsole.log("done");</code></pre></div>'
            await delay(550)
            expect(!chunk("second", "第二轮说明"), "新增同文用户行不唯一时不能接管")
            duplicate.remove()
            await delay(200)
            const resumed = chunk("second", "第二轮说明")
            expect(resumed && new URL(resumed.pageUrl).pathname === "/chat/official",
              "正式用户行唯一后应从同一路径恢复读取")
            formal.replaceWith(formal.cloneNode(true))
            secondAnswer.querySelector(".is-thinking-title").classList.remove("is-running")
            setAction("disabled")
            await delay(4100)
            expect(!done("second"), "发送空闲时仍需等待本轮联网工具结束")
            secondAnswer.querySelector(".default.is-running").classList.remove("is-running")
            await delay(2000)
            // 短暂恢复忙碌会取消已经开始的稳定计时。
            setAction("loading")
            await delay(200)
            setAction("disabled")
            await delay(3900)
            expect(!done("second"), "短暂忙碌后应重新等待满四秒")
            // 末段仅因属性变化而显现，覆盖收尾前正文改变的情况。
            const tail = document.createElement("div")
            tail.className = "markdown-container"
            tail.hidden = true
            tail.innerHTML = '<div class="markdown"><p>KIMI-END</p></div>'
            finalMarkdown.closest(".toolcall-rollup__tail-in").append(tail)
            await delay(75)
            tail.hidden = false
            await delay(150)
            expect(!done("second"), "出现新正文根后应重新计时")
            await delay(4000)
            const finalText = done("second")?.payload
            expect(finalText?.startsWith('第二轮说明 \`value\`\\n\\n' + longText) &&
              finalText.includes('- 甲\\n- 乙') &&
              finalText.includes('| 甲 | 1 |\\n| 乙 | 2 |') &&
              finalText.endsWith('\`\`\`javascript\\nconsole.log("weather");\\nconsole.log("done");\\n\`\`\`\\n\\nKIMI-END'),
              "应完整保留新轮次的长正文和 Markdown 结构")

            // 已知历史路径即使挂载了同文首行，也不能作为此次首发的正式路径。
            list.replaceChildren()
            history.pushState({}, "", "/")
            $("aside").insertAdjacentHTML("beforeend", '<a href="/chat/known">历史对话</a>')
            await send("known-path", prompt)
            await delay(200)
            appendTurn()
            list.lastElementChild.querySelector(".toolcall-rollup__tail-in .markdown p").textContent = ""
            await delay(200)
            expect(accepted("known-path"), "首发应先绑定临时路径的用户行")
            history.replaceState({}, "", "/chat/known")
            list.innerHTML = list.innerHTML
            list.firstElementChild.dataset.conversationTurnId = "known"
            list.lastElementChild.querySelector(".toolcall-rollup__tail-in .markdown p").textContent = "历史会话正文"
            setAction("disabled")
            await delay(600)
            expect(!chunk("known-path", "历史会话正文") && !done("known-path"), "侧栏基线里的路径不能接管")
            expect(clicks === 3, "每轮应只点击一次")
            $("#result").textContent = "通过"
          })().catch((error) => { $("#result").textContent = error.message })
        </script>`)
  })
  server.listen(0, "127.0.0.1")
  await once(server, "listening")

  const { stdout } = await promisify(execFile)(
    chromePath,
    [
      "--headless=new",
      "--disable-gpu",
      "--no-first-run",
      "--disable-background-networking",
      `--user-data-dir=${join(root, "profile")}`,
      "--dump-dom",
      "--virtual-time-budget=28000",
      `http://127.0.0.1:${server.address().port}/`
    ],
    { windowsHide: true, timeout: 45000 }
  )
  const result = stdout.match(/<output id="result">([^<]*)<\/output>/)?.[1]
  assert.equal(result, "通过", result || "浏览器未返回 Kimi 适配结果")
  console.log("智枢 Kimi 适配验证通过，覆盖登录、多行输入、同文续发和完整正文")
} finally {
  server.close()
  const resolved = await realpath(root)
  assert.equal(dirname(resolved).toLowerCase(), temp.toLowerCase())
  assert.match(basename(resolved), /^zhishu-kimi-/)
  await rm(resolved, {
    recursive: true,
    force: true,
    maxRetries: 10,
    retryDelay: 200
  })
}
