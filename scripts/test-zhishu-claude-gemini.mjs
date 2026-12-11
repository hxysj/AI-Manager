import assert from "node:assert/strict"
import { execFile } from "node:child_process"
import { mkdtemp, realpath, rm, writeFile } from "node:fs/promises"
import { tmpdir } from "node:os"
import { basename, dirname, join } from "node:path"
import { pathToFileURL } from "node:url"
import { promisify } from "node:util"
import { build } from "esbuild"

const temp = await realpath(tmpdir())
const directory = await mkdtemp(join(temp, "zhishu-claude-gemini-"))
const chrome =
  process.env.CHROME_PATH ||
  "C:/Program Files/Google/Chrome/Application/chrome.exe"
const prompt = "请回复本轮标记"
const fixtures = {
  claude: {
    user: `<div data-testid="user-message">${prompt}</div>`,
    composer: `<fieldset id="composer"><div class="ProseMirror" contenteditable="true">${prompt}</div><button type="button" aria-label="Send Message">发送</button></fieldset>`,
    assistant: `<div id="answer" data-test-render-count="1" data-is-streaming="true"><div class="font-claude-response"><p>本轮首段</p></div></div>`,
    tail: '<div class="font-claude-response"><p>本轮末段</p></div>'
  },
  gemini: {
    user: `<user-query><div class="query-text"><div class="query-text-line">${prompt}</div></div></user-query>`,
    composer: `<form id="composer" class="input-area"><rich-textarea><div class="ql-editor" contenteditable="true">${prompt}</div></rich-textarea><button type="button" class="send-button" aria-label="Send message">发送</button></form>`,
    assistant: '<model-response id="answer"><p>本轮首段</p></model-response>',
    tail: "<p>本轮末段</p>"
  }
}

try {
  for (const [provider, fixture] of Object.entries(fixtures)) {
    const { outputFiles } = await build({
      entryPoints: [
        `extensions/zhishu/adapter-source/src/content/${provider}.ts`
      ],
      bundle: true,
      platform: "browser",
      format: "iife",
      target: "chrome116",
      write: false
    })
    await writeFile(join(directory, `${provider}.js`), outputFiles[0].contents)
    const path = join(directory, `${provider}.html`)
    await writeFile(
      path,
      `<!doctype html><meta charset="utf-8">
      <main>${fixture.user}</main>
      ${fixture.composer}
      <div hidden><button aria-label="Stop">旧停止按钮</button></div>
      <output></output>
      <script>
        let listener
        const events = []
        chrome.runtime = {
          id: "fixture",
          onMessage: { addListener(callback) { listener = callback } },
          sendMessage(event) { events.push(event); return Promise.resolve() }
        }
      </script>
      <script src="${provider}.js"></script>
      <script>
        const main = document.querySelector("main")
        const composer = document.querySelector("#composer")
        const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms))
        const expect = (ok, message) => { if (!ok) throw new Error(message) }
        const chunks = () => events.filter(({ action }) => action === "RESPONSE_CHUNK")
        const done = () => events.find(({ action }) => action === "RESPONSE_DONE")
        let clicks = 0
        composer.querySelector("button").onclick = () => {
          clicks++
          composer.querySelector("[contenteditable]").replaceChildren()
          composer.insertAdjacentHTML("beforeend", '<button id="stop" type="button" aria-label="Stop">停止</button>')
        }
        ;(async () => {
          await new Promise((resolve) => listener({
            action: "SEND_MESSAGE", provider: "${provider}", requestId: "once", workflowId: "once",
            payload: { text: ${JSON.stringify(prompt)} }
          }, {}, resolve))
          await delay(1400)
          expect(clicks === 1, "应恰好点击一次发送")
          main.insertAdjacentHTML("beforeend", ${JSON.stringify(fixture.assistant)})
          await delay(100)
          expect(!chunks().length, "本轮用户消息出现前，应排除迟到的历史回复")
          document.querySelector("#answer").id = "orphan"
          document.querySelector("#orphan").textContent = "旧请求迟到的正文"
          document.querySelector("#orphan").removeAttribute("data-is-streaming")
          main.insertAdjacentHTML("beforeend", ${JSON.stringify(fixture.user + fixture.assistant)})
          if ("${provider}" === "gemini") {
            document.querySelector("#answer").insertAdjacentHTML("afterbegin",
              '<div class="thinking-indicator">网页思考提示</div>')
          }
          await delay(650)
          expect(chunks().some(({ payload }) => payload === "本轮首段") && !done(),
            "生成中应从当前助手容器回传首段")
          document.querySelector("#answer").insertAdjacentHTML("beforeend", ${JSON.stringify(fixture.tail)})
          await delay(6100)
          expect(!done(), "仍有停止控件时应继续等待")
          document.querySelector(".thinking-indicator")?.remove()
          document.querySelector("#stop").remove()
          document.querySelector("#answer").setAttribute("data-is-streaming", "false")
          await delay(5500)
          expect(done()?.payload === "本轮首段\\n\\n本轮末段" && clicks === 1,
            "忙碌结束后应完整回传同一轮正文：" + JSON.stringify(done()?.payload))
          const accepted = events.find(({ action, payload, turnLocator }) =>
            action === "PROVIDER_REQUEST_STATE" &&
            payload?.submission === "submitted" &&
            typeof turnLocator === "string"
          )
          expect(accepted?.turnLocator === "user-text-index:1",
            "已有同文历史时应按出现顺序定位当前用户轮次")
          const resume = await new Promise((resolve) => listener({
            action: "RESUME_RESPONSE",
            provider: "${provider}",
            requestId: "restore",
            workflowId: "restore",
            payload: {
              text: ${JSON.stringify(prompt)},
              turnLocator: accepted.turnLocator,
              pathname: location.pathname
            }
          }, {}, resolve))
          await delay(6000)
          const restored = events.find(({ action, requestId }) =>
            action === "RESPONSE_DONE" && requestId === "restore"
          )
          expect(resume?.ok && restored?.payload?.includes("本轮首段") &&
            restored.payload.includes("本轮末段") &&
            !restored.payload.includes("旧请求迟到的正文") && clicks === 1,
            "恢复应定位到第二条用户消息，且不得再次发送")
          document.querySelector("output").textContent = "通过"
        })().catch((error) => { document.querySelector("output").textContent = error.message })
      </script>`
    )
    const { stdout } = await promisify(execFile)(
      chrome,
      [
        "--headless=new",
        "--disable-gpu",
        "--no-first-run",
        "--disable-background-networking",
        `--user-data-dir=${join(directory, provider)}`,
        "--virtual-time-budget=25000",
        "--dump-dom",
        pathToFileURL(path).href
      ],
      { windowsHide: true, timeout: 45000 }
    )
    const result = stdout.match(/<output>([^<]*)<\/output>/)?.[1]
    assert.equal(result, "通过", `${provider}：${result || "页面未返回结果"}`)
    console.log(
      `智枢 ${provider} 验证通过：区分轮次、生成中回传、合并正文和完成判定`
    )
  }
} finally {
  const resolved = await realpath(directory)
  assert.equal(dirname(resolved).toLowerCase(), temp.toLowerCase())
  assert.match(basename(resolved), /^zhishu-claude-gemini-/)
  await rm(resolved, {
    recursive: true,
    force: true,
    maxRetries: 10,
    retryDelay: 150
  })
}
