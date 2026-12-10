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
const root = await mkdtemp(join(temp, "zhishu-deepseek-"))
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
      <a class="_546d736" href="/a/chat/s/history">会话历史</a>
    </aside>
    <main class="_2bd7b35"><div class="ds-virtual-list-visible-items">
      <div class="_9663006" data-virtual-list-item-key="-2"><div class="ds-message">
        <div class="ds-collapsible-text"><div><span style="white-space:pre-wrap">旧问题</span></div></div>
      </div><button>复制问题</button></div>
      <div data-virtual-list-item-key="2"><div class="ds-assistant-message-main-content">旧回答</div><button aria-label="朗读"></button></div>
    </div></main>
    <div class="_77cefa5">
      <div class="_020ab5b"><div class="_24fad49">
        <textarea class="ds-scroll-area"></textarea>
      </div></div>
      <div>
        <div class="_58b31c9">
          <div class="ds-toggle-button" tabindex="0" aria-pressed="false">深度思考</div>
          <div class="ds-toggle-button ds-toggle-button--selected" tabindex="0" aria-pressed="true">智能搜索</div>
        </div>
        <div class="f02f0e25 ds-button--iconLabelPrimary" tabindex="0"><svg></svg>　</div>
        <input type="file" multiple hidden>
        <div class="_52c986b ds-button--disabled"><svg></svg>　</div>
      </div>
    </div>
    <output id="result"></output>
    <script>
      let listener
      const events = []
      const diagnostics = []
      let confirmationDelay = 0
      const originalTimeout = window.setTimeout.bind(window)
      // 模拟后台标签页的确认回调晚于计划时间执行。
      window.setTimeout = (callback, ms, ...args) =>
        originalTimeout(callback, ms === 30000 ? ms + confirmationDelay : ms, ...args)
      console.debug = (_, details) => diagnostics.push(details)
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
      const send = (id, text, deepSeekModes) => new Promise((resolve) => listener({
        action: "SEND_MESSAGE", provider: "deepseek", requestId: id, workflowId: id,
        payload: { text, deepSeekModes }
      }, {}, resolve))
      const done = (id) => events.find((event) => event.action === "RESPONSE_DONE" && event.requestId === id)
      const accepted = (id = "send") => events.some((event) =>
        event.requestId === id && event.action === "PROVIDER_REQUEST_STATE" &&
        event.payload.state === "submission_accepted"
      )
      const prompt = '中文草稿\\n\\n  "DS  CHECK"\\n  [链接](https://example.test/original)'
      const input = $("textarea")
      const sendButton = $("._52c986b")
      let canEnableSend = false
      let clicks = 0
      let uploadClicks = 0
      let deliveredText
      const toggles = [...document.querySelectorAll(".ds-toggle-button")]
      let modeClicks = 0
      let allowModeChange = true
      toggles.forEach((toggle) => toggle.addEventListener("click", () => {
        modeClicks++
        if (allowModeChange)
          setTimeout(() => toggle.setAttribute("aria-pressed",
            String(toggle.getAttribute("aria-pressed") !== "true")), 60)
      }))
      const list = $(".ds-virtual-list-visible-items")
      const userRow = (key, text) => {
        const row = document.createElement("div")
        row.className = "_9663006"
        row.setAttribute("data-virtual-list-item-key", key)
        row.innerHTML = '<div class="ds-message"><div class="ds-collapsible-text">' +
          '<div><span style="white-space:pre-wrap"></span></div></div></div><button>复制</button>'
        row.querySelector("span").textContent = text
        return row
      }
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
        if (location.pathname === "/") {
          history.pushState({}, "", "/a/chat/s/first-" + clicks)
          return
        }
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

        const readModes = () => new Promise((resolve) => listener({
          action: "CHECK_STATUS", provider: "deepseek"
        }, {}, resolve))
        const setMode = (payload) => new Promise((resolve) => listener({
          action: "SET_DEEPSEEK_MODES", provider: "deepseek", payload
        }, {}, resolve))
        const initialModes = (await readModes()).deepSeekModes
        expect(initialModes.deepThinking === false && initialModes.smartSearch === true,
          "检测状态应回读网页开关")

        // 模拟另一个开关暂未渲染，当前开关仍能独立开启和关闭。
        toggles[0].hidden = true
        const partialModes = (await readModes()).deepSeekModes
        expect(partialModes.deepThinking === undefined && partialModes.smartSearch === true,
          "缺少深度思考时仍应读取智能搜索")
        const searchOff = await setMode("smartSearch")
        expect(searchOff.ok && searchOff.deepSeekModes.smartSearch === false &&
          searchOff.deepSeekModes.deepThinking === undefined &&
          toggles[1].getAttribute("aria-pressed") === "false",
          "另一项未读到时也能独立关闭智能搜索")
        expect((await setMode("smartSearch")).deepSeekModes.smartSearch === true,
          "智能搜索再次点击应开启")
        toggles[0].hidden = false
        expect((await setMode("deepThinking")).deepSeekModes.deepThinking === true &&
          toggles[0].getAttribute("aria-pressed") === "true" && clicks === 0,
          "深度思考应立即开启")
        expect((await setMode("deepThinking")).deepSeekModes.deepThinking === false &&
          toggles[0].getAttribute("aria-pressed") === "false",
          "深度思考再次点击应关闭")
        modeClicks = 0

        input.value = ""
        await send("disabled", prompt)
        await delay(1100)
        expect(done("disabled")?.payload.includes("error.send_action_unavailable") &&
          clicks === 0 && uploadClicks === 0, "发送键禁用时不应点击附件")

        input.value = "已有草稿"
        $("main ._9663006 span").textContent = prompt
        canEnableSend = true
        await send("send", prompt, { deepThinking: true, smartSearch: false })
        await delay(1300)
        expect(clicks === 1 && uploadClicks === 0 && deliveredText === prompt,
          "应完整替换草稿，并且只点击一次发送键：" + JSON.stringify({ clicks, uploadClicks, modeClicks, error: done("send")?.payload }))
        expect(modeClicks === 2 && toggles[0].getAttribute("aria-pressed") === "true" &&
          toggles[1].getAttribute("aria-pressed") === "false", "发送前应核对两个模式")
        expect(!accepted(), "侧栏消息、历史气泡重挂载或停止信号造成假提交")

        const wrong = userRow("-4", prompt.replace("/original", "/different"))
        list.append(wrong)
        await delay(50)
        expect(!accepted(), "链接目标不同的气泡不应确认提交")
        wrong.remove()
        const missing = userRow("-4", prompt)
        missing.replaceChildren(document.createTextNode(prompt))
        const repeated = userRow("-4", prompt)
        const conflicting = userRow("-4", "另一条正文")
        list.append(missing)
        await delay(50)
        expect(!accepted(), "新版用户行缺少正文根时不应确认提交")
        missing.remove()
        list.append(repeated, conflicting)
        await delay(50)
        expect(!accepted(), "候选轮次键重复时不应确认提交")
        repeated.remove()
        conflicting.remove()
        // 旧同文气泡移出虚拟列表，只保留旧答案和新增气泡，可见同文数没有增加。
        $('[data-virtual-list-item-key="-2"]').remove()
        const originalAnswer = $('[data-virtual-list-item-key="2"]')
        const remountedAnswer = originalAnswer.cloneNode(true)
        const duplicateAnswer = originalAnswer.cloneNode(true)
        originalAnswer.replaceWith(remountedAnswer, duplicateAnswer)
        const newUser = userRow("-6", prompt)
        list.append(newUser)
        await delay(50)
        expect(!accepted(), "旧用户行已卸载且旧助手键重复时不应恢复锚点")
        duplicateAnswer.remove()
        await delay(500)
        expect(!accepted(), "只有本轮用户行，还不能确认网页接收")
        list.insertAdjacentHTML("beforeend",
          '<div class="bubble-message-wrap" data-virtual-list-item-key="7">' +
          '<div class="ds-think-content"><div class="ds-markdown">思考过程</div></div>' +
          '<div class="content"><div class="ds-markdown ds-assistant-message-main-content"><p>本轮正文</p>' +
          '<div class="message-action-bar">操作栏</div></div><p>外层容器附加文本</p></div></div>')
        await delay(4400)
        expect(accepted() && !done("send"), "主列表新气泡应确认提交，并等待生成结束")
        newUser.replaceWith(newUser.cloneNode(true))
        sendButton.removeAttribute("aria-label")
        sendButton.classList.add("ds-button--disabled")
        sendButton.removeAttribute("tabindex")
        const answer = $('[data-virtual-list-item-key="7"]')
        answer.insertAdjacentHTML("afterend", '<div data-virtual-list-item-key="8"><div class="ds-assistant-message-main-content">其他版本</div><button aria-label="朗读"></button></div>')
        await delay(1500)
        expect(!done("send"), "没有本版本结束信号时，静默和其他版本的操作栏不能结束任务")
        const finalAnswer = answer.cloneNode(true)
        finalAnswer.querySelector(".ds-think-content").remove()
        finalAnswer.querySelector(".ds-assistant-message-main-content").insertAdjacentHTML("beforeend", "<p>结束标记</p>")
        finalAnswer.insertAdjacentHTML("beforeend", '<button aria-label="朗读"></button>')
        answer.replaceWith(finalAnswer)
        await delay(6800)
        expect(done("send")?.payload === "本轮正文\\n\\n结束标记",
          "回复应来自本轮正文：" + JSON.stringify(done("send")?.payload))
        expect(done("send")?.thinking === "思考过程", "折叠后仍保留本轮已读思考")
        expect(clicks === 1 && uploadClicks === 0, "测试期间发生额外点击")

        list.replaceChildren()
        await send("loading", prompt)
        await delay(3200)
        expect(done("loading")?.payload.includes("error.conversation_loading") &&
          clicks === 1, "历史未挂载时应等待基线，且不能点击发送")
        list.append(userRow("-2", prompt))
        await delay(50)
        expect(!accepted("loading"), "历史恢复后不能确认已结束的请求")

        list.replaceChildren()
        history.pushState({}, "", "/")
        input.value = ""
        confirmationDelay = 500
        await send("first", prompt)
        await delay(700)
        expect(clicks === 2 && location.pathname === "/a/chat/s/first-2" &&
          !accepted("first"), "首发仅切路由不能确认送达")
        await delay(30800)
        expect(done("first")?.payload.includes("error.submission_uncertain") &&
          clicks === 2, "首发未出现气泡应保留单次发送并返回待核对状态")
        const lastObservation = diagnostics.at(-1)
        expect(lastObservation?.plannedMs === 30000 &&
          lastObservation.observedMs >= 30500 &&
          lastObservation.userMessageCount === 0,
          "超时诊断应同时记录计划和实际采样时间")
        sendButton.removeAttribute("aria-label")

        history.pushState({}, "", "/")
        await send("fresh", prompt, { deepThinking: true })
        await delay(700)
        list.append(userRow("-2", prompt))
        list.insertAdjacentHTML("beforeend",
          '<div data-virtual-list-item-key="2"><div class="ds-assistant-message-main-content">首发回答</div><button aria-label="朗读"></button></div>')
        sendButton.removeAttribute("aria-label")
        await delay(5500)
        expect(accepted("fresh") && done("fresh")?.payload === "首发回答" &&
          clicks === 3 && modeClicks === 2, "空白首发应绑定新会话，不重复点击已开启的模式")

        // 用户消息已确认，但网页没有提供生成信号，首段可以晚于旧的空正文期限。
        const slowPrompt = "请回复慢速首段"
        await send("slow-first", slowPrompt)
        await delay(700)
        list.append(userRow("-4", slowPrompt))
        list.insertAdjacentHTML("beforeend", '<div data-virtual-list-item-key="4"><div class="ds-assistant-message-main-content"></div></div>')
        sendButton.removeAttribute("aria-label")
        await delay(126000)
        expect(accepted("slow-first") && !done("slow-first") && clicks === 4,
          "已确认的慢速回复应继续等待正文，且不重复点击")
        $('[data-virtual-list-item-key="4"]').innerHTML =
          '<div class="ds-assistant-message-main-content">延迟出现的回答</div><button aria-label="朗读"></button>'
        await delay(5500)
        expect(done("slow-first")?.payload === "延迟出现的回答" &&
          clicks === 4, "首段延迟超过两分钟后仍应读取本轮回复")

        allowModeChange = false
        await send("blocked-mode", prompt, { smartSearch: true })
        await delay(1800)
        expect(done("blocked-mode")?.payload.includes("error.deepseek_mode_unconfirmed") &&
          clicks === 4 && modeClicks === 3, "开关回读失败时应停止发送")

        await send("network", prompt)
        await delay(700)
        const failedRow = userRow("-5", prompt)
        failedRow.insertAdjacentHTML("beforeend", '<div>请检查网络后重试</div>')
        list.append(failedRow)
        sendButton.className = "_52c986b ds-button--warning ds-button--circle"
        sendButton.setAttribute("role", "button")
        sendButton.removeAttribute("aria-label")
        await delay(200)
        expect(!accepted("network") && done("network")?.payload.includes("error.deepseek_send_network") &&
          clicks === 5, "失败用户气泡和网络重试按钮应直接报告失败")

        $("._77cefa5").insertAdjacentHTML("afterend",
          '<form><div class="ds-textarea-wrapper"><textarea name="search"></textarea></div><button>发送</button></form>')
        $("._77cefa5").remove()
        expect(status() === true, "旧版编辑器应继续可用")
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
      "--virtual-time-budget=215000",
      `http://127.0.0.1:${server.address().port}/a/chat/s/fixture`
    ],
    { windowsHide: true, timeout: 45000 }
  )
  const result = stdout.match(/<output id="result">([^<]*)<\/output>/)?.[1]
  assert.equal(result, "通过", result || "浏览器未返回 DeepSeek 适配结果")
  console.log(
    "智枢 DeepSeek 适配验证通过，覆盖同文重发、历史恢复、首发会话和回复重挂载"
  )
} finally {
  server.close()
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
