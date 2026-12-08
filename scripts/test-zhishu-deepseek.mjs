import assert from "node:assert/strict"
import { execFile } from "node:child_process"
import { mkdtemp, realpath, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import { basename, dirname, join } from "node:path"
import { pathToFileURL } from "node:url"
import { promisify } from "node:util"
import { build } from "esbuild"

const temp = await realpath(tmpdir())
const root = await mkdtemp(join(temp, "zhishu-deepseek-"))
const executable =
  process.env.CHROME_PATH ||
  "C:/Program Files/Google/Chrome/Application/chrome.exe"

try {
  const { outputFiles } = await build({
    entryPoints: ["extensions/zhishu/adapter-source/src/content/deepseek.ts"],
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
    <aside class="_3586175">
      <div class="_2afd28d" hidden>账户</div>
      <a class="_546d736" href="#history">会话历史</a>
    </aside>
    <main class="_2bd7b35">
      <div class="_9663006" style="white-space:pre-wrap">旧问题</div>
      <div class="bubble-message-wrap"><div class="content">旧回答</div></div>
    </main>
    <div class="_77cefa5">
      <div class="_020ab5b"><div class="_24fad49">
        <textarea class="ds-scroll-area"></textarea>
      </div></div>
      <div>
        <div class="f02f0e25 ds-button--iconLabelPrimary" tabindex="0"><svg></svg>　</div>
        <input type="file" multiple hidden>
        <div class="_52c986b ds-button--disabled"><svg></svg>　</div>
      </div>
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
      const status = () => {
        listener({ action: "CHECK_STATUS" }, {}, () => {})
        return events.findLast((event) => event.action === "STATUS_REPORT")?.payload.loggedIn
      }
      const send = (id, text) => new Promise((resolve) => listener({
        action: "SEND_MESSAGE", provider: "deepseek", requestId: id, workflowId: id,
        payload: { text }
      }, {}, resolve))
      const done = (id) => events.find((event) => event.action === "RESPONSE_DONE" && event.requestId === id)
      const accepted = () => events.some((event) =>
        event.requestId === "send" && event.action === "PROVIDER_REQUEST_STATE" &&
        event.payload.state === "submission_accepted"
      )
      const prompt = '中文草稿\\n\\n  "DS-CHECK"'
      const input = $("textarea")
      const sendButton = $("._52c986b")
      let canEnableSend = false
      let clicks = 0
      let uploadClicks = 0
      let deliveredText
      $(".f02f0e25").addEventListener("click", () => uploadClicks++)
      input.addEventListener("input", () => {
        // 模拟写入后异步启用，空框控件和回形针始终挂在页面上。
        if (!canEnableSend) return
        setTimeout(() => {
          sendButton.classList.remove("ds-button--disabled")
          sendButton.tabIndex = 0
        }, 280)
      })
      sendButton.addEventListener("click", () => {
        clicks++
        deliveredText = input.value
        input.value = ""
        sendButton.setAttribute("aria-label", "停止生成")
        const oldUser = $("main ._9663006")
        oldUser.replaceWith(oldUser.cloneNode(true))
        // 上下文外即使出现相同用户文本，也不能成为提交证据。
        const sidebarText = document.createElement("div")
        sidebarText.className = "_9663006"
        sidebarText.textContent = prompt
        sidebarText.style.whiteSpace = "pre-wrap"
        $("aside").append(sidebarText)
      })

      ;(async () => {
        expect(status() === true, "新版主输入框或折叠账户节点未识别")
        document.body.insertAdjacentHTML("afterbegin", '<div role="dialog">搜索历史 <input></div>')
        expect(status() === null, "弹窗阻断时应暂停")
        $('[role="dialog"]').remove()
        expect(status() === true, "关闭弹窗后应恢复就绪")

        input.value = "已有草稿"
        await send("draft", prompt)
        await delay(10)
        expect(input.value === "已有草稿" && done("draft")?.payload.includes("error.existing_draft"),
          "原草稿应保留并返回冲突")

        input.value = ""
        await send("disabled", prompt)
        await delay(1100)
        expect(done("disabled")?.payload.includes("error.send_action_unavailable") &&
          clicks === 0 && uploadClicks === 0, "发送键禁用时不应点击附件")

        input.value = ""
        $("main ._9663006").textContent = prompt
        canEnableSend = true
        await send("send", prompt)
        await delay(700)
        expect(clicks === 1 && uploadClicks === 0 && deliveredText === prompt,
          "唯一发送键应接收精确文本并仅点击一次")
        expect(!accepted(), "侧栏消息、历史气泡重挂载或停止信号造成假提交")

        $("main").insertAdjacentHTML("beforeend",
          '<div data-role="user" style="white-space:pre-wrap"></div>' +
          '<div class="bubble-message-wrap"><div class="thinking-region"><div class="ds-markdown">思考过程</div></div>' +
          '<div class="content"><div class="ds-assistant-message-main-content"><div class="ds-markdown"><p>本轮正文</p></div>' +
          '<div class="message-action-bar">操作栏</div></div><p>外层容器附加文本</p></div></div>')
        $('[data-role="user"]').textContent = prompt
        await delay(4400)
        expect(accepted() && !done("send"), "主列表新气泡应确认提交，并等待生成结束")
        sendButton.removeAttribute("aria-label")
        sendButton.classList.add("ds-button--disabled")
        sendButton.removeAttribute("tabindex")
        $(".ds-assistant-message-main-content .ds-markdown").insertAdjacentHTML("beforeend", "<p>结束标记</p>")
        await delay(6800)
        expect(done("send")?.payload === "本轮正文\\n\\n结束标记",
          "回复应来自本轮正文：" + JSON.stringify(done("send")?.payload))
        expect(clicks === 1 && uploadClicks === 0, "测试期间发生额外点击")

        $("._77cefa5").insertAdjacentHTML("afterend",
          '<form><div class="ds-textarea-wrapper"><textarea name="search"></textarea></div><button>发送</button></form>')
        $("._77cefa5").remove()
        expect(status() === true, "旧版编辑器应继续可用")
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
      "--virtual-time-budget=17000",
      pathToFileURL(html).href
    ],
    { windowsHide: true, timeout: 45000 }
  )
  const result = stdout.match(/<output id="result">([^<]*)<\/output>/)?.[1]
  assert.equal(result, "通过", result || "浏览器未返回 DeepSeek 适配结果")
  console.log(
    "智枢 DeepSeek 适配验证通过，覆盖输入、单次发送、侧栏隔离与回复提取"
  )
} finally {
  const resolved = await realpath(root)
  assert.equal(dirname(resolved).toLowerCase(), temp.toLowerCase())
  assert.match(basename(resolved), /^zhishu-deepseek-/)
  await rm(resolved, {
    recursive: true,
    force: true,
    maxRetries: 10,
    retryDelay: 200
  })
}
