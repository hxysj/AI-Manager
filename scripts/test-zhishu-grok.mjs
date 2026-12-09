import assert from "node:assert/strict"
import { execFile } from "node:child_process"
import { mkdtemp, realpath, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import { basename, dirname, join } from "node:path"
import { pathToFileURL } from "node:url"
import { promisify } from "node:util"
import { build } from "esbuild"

const temp = await realpath(tmpdir())
const root = await mkdtemp(join(temp, "zhishu-grok-"))
const executable =
  process.env.CHROME_PATH ||
  "C:/Program Files/Google/Chrome/Application/chrome.exe"

try {
  const { outputFiles } = await build({
    stdin: {
      resolveDir: process.cwd(),
      contents: `
        import "./extensions/zhishu/adapter-source/src/content/grok"
        import { readGrokUserMessageText } from "./extensions/zhishu/adapter-source/src/content/grokUserMessage"
        window.readGrokUserMessageText = readGrokUserMessageText
      `
    },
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
    <style>main { height: 160px; overflow: auto; }</style>
    <form data-testid="chat-input">
      <textarea aria-label="Ask Grok anything"></textarea>
      <button type="submit" data-testid="chat-submit">发送</button>
    </form>
    <main data-testid="chat-transcript-scroller" role="log" data-transcript-renderer="plane" aria-busy="false">
      <div data-plane-row="gateway:P1"><div id="response-old-user" data-user-message-row>
        <div data-testid="user-message" aria-labelledby="turn-heading-old-user">
          <h2 id="turn-heading-old-user" data-no-copy="true">你</h2><span data-bubble-text>请只回复 GROK-CHECK-4837</span>
        </div>
      </div></div>
      <div id="response-old-answer"><div data-testid="assistant-message">
        <h2>Grok</h2><div data-response-markdown="true"><p>历史正文</p></div>
      </div></div>
    </main>
    <aside><div class="response-content-markdown">侧栏内容</div><button data-testid="chat-stop">其他区域的停止键</button></aside>
    <output id="result"></output>
    <script>
      let listener
      const events = []
      const diagnostics = []
      console.debug = (title, details) => diagnostics.push({ title, ...details })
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
      const prompt = "请只回复 GROK-CHECK-4837"
      const list = $("main")
      const input = $("textarea")
      let clicks = 0
      const send = (id, text) => new Promise((resolve) => listener({
        action: "SEND_MESSAGE", provider: "grok", requestId: id, workflowId: id,
        payload: { text }
      }, {}, resolve))
      const accepted = (id) => events.some((event) => event.requestId === id &&
        event.action === "PROVIDER_REQUEST_STATE" && event.payload.state === "submission_accepted")
      const done = (id) => events.find((event) => event.requestId === id && event.action === "RESPONSE_DONE")
      $("form").addEventListener("submit", (event) => {
        event.preventDefault()
        clicks++
        input.value = ""
        const oldRow = $("#response-old-user")
        if (oldRow) oldRow.replaceWith(oldRow.cloneNode(true))
      })

      ;(async () => {
        const sample = document.createElement("div")
        sample.innerHTML = '<h2 data-no-copy="true">你</h2>' +
          '<div data-testid="user-message-actions">复制文本</div><p>脱敏草稿</p>'
        expect(window.readGrokUserMessageText(sample) === "脱敏草稿", "回退读取应排除气泡外壳")
        sample.innerHTML = '<h2>你</h2><div class="response-content-markdown"><p>中文说明</p>' +
          '<ol><li>第一项<ul><li>子项</li></ul></li></ol>' +
          '<pre><code class="language-javascript">  const x = "a  b";</code></pre></div>'
        const legacy = window.readGrokUserMessageText(sample)
        expect(legacy.includes("1. 第一项") && legacy.includes("- 子项") &&
          legacy.includes('  const x = "a  b";') && !legacy.includes("你"),
          "旧版正文应保留列表、代码缩进和引号内空格 " + JSON.stringify(legacy))

        await send("modern", prompt)
        await delay(1100)
        expect(clicks === 1 && !accepted("modern"), "同文旧气泡重挂载不能确认提交")
        // 同文续发时，虚拟列表移出旧气泡，可见同文计数不增加。
        $("#response-old-user").closest("[data-plane-row]").remove()
        list.insertAdjacentHTML("beforeend",
          '<div data-plane-row="gateway:P3"><div id="response-current-user" data-user-message-row>' +
          '<div data-testid="user-message" aria-labelledby="turn-heading-current-user">' +
          '<h2 id="turn-heading-current-user" data-no-copy="true">你</h2><span data-bubble-text>' + prompt + '</span></div></div></div>' +
          '<div style="height: 400px">占位行</div>' +
          '<div id="response-current-answer"><div data-testid="assistant-message"><h2>Grok</h2>' +
          '<div data-testid="conversation-trace-slot"><div data-response-markdown="true">思考区内容</div></div></div></div>')
        list.scrollTop = list.scrollHeight
        await delay(10200)
        expect(accepted("modern") && !done("modern"), "同文计数持平时应按新行确认并等待正文")
        expect($("#response-current-user").getBoundingClientRect().bottom < list.getBoundingClientRect().top,
          "用户锚点应滚出可视区域")
        expect(!events.some((event) => event.requestId === "modern" &&
          event.action === "RESPONSE_CHUNK"), "标题和思考区不能成为首段正文")

        const currentUser = $("#response-current-user")
        currentUser.replaceWith(currentUser.cloneNode(true))
        const answer = $("#response-current-answer [data-testid=assistant-message]")
        answer.setAttribute("data-streaming", "true")
        answer.insertAdjacentHTML("beforeend",
          '<div data-response-markdown="true" style="min-height: 10px"></div>' +
          '<div class="response-content-markdown"><p>春</p></div>')
        await delay(50)
        expect(events.some((event) => event.requestId === "modern" &&
          event.action === "RESPONSE_CHUNK" && event.payload === "春"),
          "新版正文根为空时应读取同一个助手气泡的旧版正文")
        list.insertAdjacentHTML("beforeend",
          '<div data-testid="assistant-message"><div data-response-markdown="true"><p>秋</p></div></div>')
        await delay(8200)
        expect(!done("modern"), "同轮前一个助手气泡仍在流式更新时应继续等待")
        const body = answer.querySelector(':scope > [data-response-markdown="true"]')
        answer.querySelector(".response-content-markdown").remove()
        body.outerHTML = '<div data-response-markdown="true" aria-hidden="true">隐藏副本</div>' +
          '<div data-response-markdown="true"><p>春</p><div data-response-markdown="true"><p>夏</p></div></div>'
        $("#response-current-answer").nextElementSibling.insertAdjacentHTML("beforeend",
          '<div data-response-markdown="true"><p>GROK-END-4837</p></div>')
        answer.removeAttribute("data-streaming")
        list.insertAdjacentHTML("beforeend",
          '<div data-testid="user-message"><div data-bubble-text>下一轮问题</div></div>' +
          '<div data-testid="assistant-message" data-is-streaming="true"><div data-response-markdown="true">下一轮回复</div></div>')
        list.insertAdjacentHTML("afterend",
          '<div role="status" aria-live="polite" data-visually-hidden>Grok 已完成回复</div>')
        await delay(5000)
        expect(!done("modern"), "全局完成提示不能跳过正文稳定期")
        await delay(3400)
        expect(done("modern")?.payload === "春\\n\\n夏\\n\\n秋\\n\\nGROK-END-4837",
          "应按本轮正文根顺序回传四段 " + JSON.stringify(done("modern")?.payload))
        expect(clicks === 1, "本轮只能发送一次")

        $('[data-is-streaming="true"]').removeAttribute("data-is-streaming")
        await send("unconfirmed", "网页没有挂载气泡的样本")
        await delay(11600)
        const observation = diagnostics.at(-1)
        expect(clicks === 2 && done("unconfirmed")?.payload.includes("error.send_unconfirmed") &&
          observation?.plannedMs === 10000 && observation.observedMs >= 10000 &&
          observation.baselineMatchingCount === 0 && observation.matchingCount === 0 &&
          observation.userMessageCount === 2, "未确认提交时应记录采样时点与匹配数")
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
      "--virtual-time-budget=43000",
      pathToFileURL(html).href
    ],
    { windowsHide: true, timeout: 45000 }
  )
  const result = stdout.match(/<output id="result">([^<]*)<\/output>/)?.[1]
  assert.equal(result, "通过", result || "浏览器未返回 Grok 适配结果")
  console.log(
    "智枢 Grok 适配验证通过，覆盖新版气泡、旧版长稿、四段正文和确认诊断"
  )
} finally {
  const resolved = await realpath(root)
  assert.equal(dirname(resolved).toLowerCase(), temp.toLowerCase())
  assert.match(basename(resolved), /^zhishu-grok-/)
  await rm(resolved, {
    recursive: true,
    force: true,
    maxRetries: 10,
    retryDelay: 200
  })
}
