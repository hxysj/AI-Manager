import assert from "node:assert/strict"
import { execFile } from "node:child_process"
import { mkdtemp, realpath, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import { dirname, join } from "node:path"
import { pathToFileURL } from "node:url"
import { promisify } from "node:util"
import { build } from "esbuild"

const temp = await realpath(tmpdir())
const root = await mkdtemp(join(temp, "zhishu-chatgpt-"))
const executable =
  process.env.CHROME_PATH ||
  "C:/Program Files/Google/Chrome/Application/chrome.exe"

try {
  const { outputFiles } = await build({
    entryPoints: ["extensions/zhishu/adapter-source/src/content/chatgpt.ts"],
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
    <button aria-label="打开个人资料菜单">账户</button>
    <main id="conversation">
      <article id="old-user" data-turn-key="old-user">
        <div data-user-message-bubble>请回复 <span>本轮标记</span></div>
        <form data-testid="message-composer" id="edit-form">
          <div class="ProseMirror" contenteditable="true">旧消息草稿</div>
          <button type="submit" aria-label="发送">保存修改</button>
        </form>
      </article>
      <article data-turn-key="old-answer" data-talvt-turn-state="complete">
        <div data-markdown-text-style="assistant-message">历史回答</div>
        <div class="turn-action-controls"><button aria-label="复制">复制</button></div>
      </article>
    </main>
    <form hidden><div class="ProseMirror" contenteditable="true"></div></form>
    <form id="composer" data-chatgpt-composer>
      <div id="editor" class="ProseMirror" contenteditable="true"></div>
      <button id="send" type="submit" aria-label="发送" disabled>发送</button>
    </form>
    <div id="hidden-stop" style="display:none">
      <button aria-label="停止">停止</button>
    </div>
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
      const latestStatus = () => events.findLast((event) => event.action === "STATUS_REPORT")?.payload.loggedIn
      const send = (id) => new Promise((resolve) => listener({
        action: "SEND_MESSAGE", provider: "chatgpt", requestId: id, workflowId: id,
        payload: { text: "请回复 本轮标记" }
      }, {}, resolve))
      const done = () => events.find((event) => event.action === "RESPONSE_DONE")
      let clicks = 0
      let editClicks = 0
      let sentText
      $("#edit-form").addEventListener("submit", (event) => {
        event.preventDefault()
        editClicks++
      })
      $("#composer").addEventListener("input", () => {
        // 按钮在第一次查找后才启用，覆盖查找期间的状态变化。
        setTimeout(() => { $("#send").disabled = false }, 950)
      })
      $("#composer").addEventListener("submit", (event) => {
        event.preventDefault()
        clicks++
        sentText = $("#editor").textContent
        $("#old-user").replaceWith($("#old-user").cloneNode(true))
        $("#editor").replaceChildren()
        $("#composer").insertAdjacentHTML("beforeend", '<button id="stop" type="button" aria-label="停止">停止</button>')
        $("#conversation").insertAdjacentHTML("beforeend",
          '<article data-turn-key="orphan" data-talvt-turn-state="complete"><div data-markdown-text-style="assistant-message">旧请求迟到的回复</div></article>')
      })

      ;(async () => {
        expect(latestStatus() === true, "仅带中文标签的账户菜单未识别")
        $("#composer").insertAdjacentHTML("afterend", '<div role="dialog" aria-modal="true">搜索</div>')
        listener({ action: "CHECK_STATUS" }, {}, () => {})
        expect(latestStatus() === null, "模态窗口阻断时应为检查中")
        $('[role="dialog"]').remove()
        listener({ action: "CHECK_STATUS" }, {}, () => {})
        expect(latestStatus() === true, "关闭模态窗口后应恢复就绪")

        $("#editor").textContent = "已有草稿"
        expect((await send("test")).ok, "问题未写入主输入框")
        await delay(1400)
        expect(clicks === 1 && editClicks === 0, "主表单未恰好提交一次")
        expect(sentText === "请回复 本轮标记", "主输入框的草稿没有被完整替换")
        expect($("#edit-form [contenteditable]").textContent === "旧消息草稿",
          "不应改动历史消息的编辑框")
        expect(!events.some((event) =>
          event.action === "PROVIDER_REQUEST_STATE" && event.payload.state === "submission_accepted"
        ), "旧用户气泡重挂载后被误认为本轮提交")
        $("#conversation").insertAdjacentHTML("beforeend",
          '<article id="new-user" data-turn-key="new-user"><div data-user-message-bubble>请回复 本轮标记</div></article>')
        // 送达后没有生成信号，首段晚于两分钟时仍应继续接收。
        const stop = $("#stop")
        stop.remove()
        await delay(126000)
        expect(events.some((event) =>
          event.action === "PROVIDER_REQUEST_STATE" && event.payload.state === "submission_accepted"
        ) && !done(), "已送达的 ChatGPT 请求应继续等待首段")
        $("#composer").append(stop)
        $("#conversation").insertAdjacentHTML("beforeend",
          '<article id="new-answer" data-turn-key="new-answer" data-talvt-turn-state="streaming">' +
          '<div data-chatgpt-assistant-response data-final-response><div data-response-body>' +
          '<div data-markdown-text-style="assistant-message"><p>本轮正文开头</p></div>' +
          '</div></div><div data-markdown-text-style="assistant-message">暂存面板</div></article>')
        await delay(100)
        expect(events.some((event) =>
          event.action === "PROVIDER_REQUEST_STATE" && event.payload.state === "submission_accepted"
        ), "新增用户轮次未确认")
        $("#new-user").replaceWith($("#new-user").cloneNode(true))
        $("#stop").remove()
        await delay(3500)
        expect(!done(), "停止按钮消失时错误收尾")

        $("#new-answer [data-markdown-text-style]").insertAdjacentHTML("beforeend", "<p>本轮结束标记</p>")
        $("#new-answer").setAttribute("data-talvt-turn-state", "complete")
        $("#new-answer").insertAdjacentHTML("beforeend", '<div class="turn-action-controls"><button aria-label="复制">复制</button></div>')
        const duplicate = $("#conversation").cloneNode(true)
        duplicate.style.opacity = "0"
        duplicate.querySelector("#new-answer [data-response-body]").textContent = "无效会话副本"
        document.body.append(duplicate)
        await delay(6500)
        expect(done()?.payload === "本轮正文开头\\n\\n本轮结束标记",
          "完成回复错误：" + JSON.stringify(done()?.payload))
        expect(clicks === 1 && editClicks === 0, "发生重复提交")

        $("#composer").insertAdjacentHTML("beforeend",
          '<button type="submit" aria-label="发送">第二个发送候选</button>')
        expect((await send("ambiguous")).ok, "第二次回读未完成")
        await delay(2300)
        expect(events.find((event) =>
          event.action === "RESPONSE_DONE" && event.requestId === "ambiguous"
        )?.payload.includes("error.send_action_unavailable"), "存在多个候选时应停止发送")
        expect(clicks === 1, "存在多个候选时误点发送")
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
      "--virtual-time-budget=145000",
      pathToFileURL(html).href
    ],
    { windowsHide: true, timeout: 45000 }
  )
  const result = stdout.match(/<output id="result">([^<]*)<\/output>/)?.[1]
  assert.equal(result, "通过", result || "浏览器未返回 ChatGPT 适配结果")
  console.log(
    "智枢 ChatGPT 适配验证通过：中文登录和发送、历史轮次重挂载、本轮完成与正文隔离"
  )
} finally {
  const resolved = await realpath(root)
  assert.equal(dirname(resolved).toLowerCase(), temp.toLowerCase())
  await rm(resolved, {
    recursive: true,
    force: true,
    maxRetries: 10,
    retryDelay: 200
  })
}
