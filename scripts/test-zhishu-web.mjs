import assert from "node:assert/strict"
import { attachZhishuWeb } from "../extensions/zhishu/zhishu-web.js"

function chromeEvent() {
  const handlers = new Set()
  return {
    addListener(handler) {
      handlers.add(handler)
    },
    removeListener(handler) {
      handlers.delete(handler)
    },
    fire(...args) {
      for (const handler of handlers) handler(...args)
    }
  }
}

const runtimeMessages = chromeEvent()
const tabEvents = { onRemoved: chromeEvent(), onUpdated: chromeEvent() }
const tab = {
  id: 7,
  url: "https://chatgpt.com/c/one",
  status: "complete",
  active: true
}
const secondTab = {
  id: 8,
  url: "https://chatgpt.com/c/two",
  status: "complete",
  active: false
}
const otherProvider = {
  id: 9,
  url: "https://claude.ai/new",
  status: "complete"
}
const deepseek = {
  id: 10,
  url: "https://chat.deepseek.com/",
  status: "complete"
}
const doubao = {
  id: 11,
  url: "https://www.doubao.com/chat",
  status: "complete"
}
const unrelatedDoubao = {
  id: 12,
  url: "https://www.doubao.com/tools",
  status: "complete",
  active: true
}
const tabs = [tab, secondTab, otherProvider, deepseek, doubao, unrelatedDoubao]
const sent = []
let topDocument = "document-one"
let unblockProbe
let holdProbe = false
const documentFor = (id) => (id === tab.id ? topDocument : `document-${id}`)

globalThis.chrome = {
  runtime: { onMessage: runtimeMessages },
  tabs: {
    ...tabEvents,
    query: async () => tabs,
    get: async (id) => tabs.find((item) => item.id === id),
    sendMessage: async (tabId, message, options) => {
      const target = tabs.find((item) => item.id === tabId)
      const documentId = documentFor(tabId)
      assert.equal(options.documentId, documentId)
      if (message.action === "CHECK_STATUS") {
        runtimeMessages.fire(
          {
            action: "STATUS_REPORT",
            provider: message.provider,
            payload: { loggedIn: true }
          },
          { tab: target, frameId: 0, documentId, url: target.url }
        )
      } else {
        sent.push(message)
      }
      return { ok: true }
    }
  },
  scripting: {
    executeScript: async ({ target }) => {
      if (holdProbe)
        await new Promise((resolve) => {
          unblockProbe = resolve
        })
      assert.notEqual(
        target.tabId,
        otherProvider.id,
        "组织中未配置的站点不得注入适配器"
      )
      assert.notEqual(
        target.tabId,
        unrelatedDoubao.id,
        "豆包非会话页面不得注入适配器"
      )
      return [
        {
          documentId: documentFor(target.tabId),
          result: tabs.find((item) => item.id === target.tabId).url
        }
      ]
    }
  }
}

const output = []
const bridge = attachZhishuWeb({ postMessage: (value) => output.push(value) })
const settled = async (predicate) => {
  for (let index = 0; index < 80 && !predicate(); index += 1) {
    await new Promise((resolve) => setTimeout(resolve, 2))
  }
  assert.ok(predicate())
}
const resultFor = (id) =>
  output.find((value) => value.type === "web-result" && value.id === id)
const ask = (id, pathname = "/c/one") =>
  bridge.handle({
    id,
    method: "web-send",
    params: {
      provider: "chatgpt",
      tabId: tab.id,
      documentId: topDocument,
      pathname,
      text: "本地测试问题"
    }
  })
const reply = (id, documentId, action, payload) =>
  runtimeMessages.fire(
    { action, provider: "chatgpt", requestId: id, workflowId: id, payload },
    { tab, frameId: 0, documentId, url: tab.url }
  )

try {
  const scope = [
    { id: "chair", provider: "chatgpt" },
    { id: "critic", provider: "chatgpt" },
    { id: "planner", provider: "grok" }
  ]
  bridge.handle({
    id: "status",
    method: "web-status",
    params: { members: scope }
  })
  await settled(() => resultFor("status"))
  assert.deepEqual(
    resultFor("status").data.map((item) => [
      item.memberId,
      item.status,
      item.tabId
    ]),
    [
      ["chair", "ready", tab.id],
      ["critic", "ready", secondTab.id],
      ["planner", "closed", undefined]
    ]
  )

  ask("wrong-conversation", "/c/older")
  await settled(() => resultFor("wrong-conversation"))
  assert.match(resultFor("wrong-conversation").error, /会话已切换/)
  assert.equal(sent.length, 0)

  ask("question")
  await settled(() => sent.some((message) => message.requestId === "question"))
  ask("second")
  await settled(() => resultFor("second"))
  assert.match(resultFor("second").error, /另一条问题/)
  reply("question", "other-document", "RESPONSE_DONE", "不属于当前标签页的回复")
  assert.equal(resultFor("question"), undefined)
  reply("question", topDocument, "RESPONSE_CHUNK", "一部分回答")
  reply("question", topDocument, "RESPONSE_DONE", "完整回答")
  assert.equal(
    output.find((value) => value.type === "web-progress").data.text,
    "一部分回答"
  )
  assert.equal(resultFor("question").data.pathname, "/c/one")
  assert.equal(resultFor("question").data.text, "完整回答")

  holdProbe = true
  ask("cancelled")
  await settled(() => unblockProbe)
  bridge.handle({
    id: "stop",
    method: "web-stop",
    params: { requestId: "cancelled" }
  })
  await settled(() => resultFor("cancelled"))
  holdProbe = false
  unblockProbe()
  await settled(() => resultFor("stop"))
  assert.equal(resultFor("stop").data.stopped, true)
  assert.ok(!sent.some((message) => message.requestId === "cancelled"))
  bridge.handle({
    id: "settled-status",
    method: "web-status",
    params: { members: scope }
  })
  await settled(() => resultFor("settled-status"))

  topDocument = "document-two"
  tab.url = "https://chatgpt.com/c/two"
  tabEvents.onUpdated.fire(tab.id, { status: "loading" })
  ask("new-conversation", "/c/two")
  await settled(() =>
    sent.some((message) => message.requestId === "new-conversation")
  )
  tabEvents.onRemoved.fire(tab.id)
  assert.match(resultFor("new-conversation").error, /标签页已关闭/)
  // 同一组织的第六位成员也应收到状态，两家新站点必须保留原文并返回实际会话路径。
  const members = [
    ...scope,
    { id: "fourth", provider: "gemini" },
    { id: "fifth", provider: "deepseek" },
    { id: "sixth", provider: "doubao" }
  ]
  bridge.handle({ id: "six", method: "web-status", params: { members } })
  await settled(() => resultFor("six"))
  assert.equal(resultFor("six").data.length, 6)
  assert.equal(resultFor("six").data[5].tabId, doubao.id)
  const prompt = "  第一行\n\n    带缩进的第三行  "
  for (const [provider, target, pathname] of [
    ["deepseek", deepseek, "/a/chat/s/fixture"],
    ["doubao", doubao, "/chat/fixture"]
  ]) {
    bridge.handle({
      id: provider,
      method: "web-send",
      params: {
        provider,
        tabId: target.id,
        documentId: documentFor(target.id),
        pathname: new URL(target.url).pathname,
        text: prompt
      }
    })
    await settled(() => sent.some((item) => item.requestId === provider))
    assert.equal(
      sent.find((item) => item.requestId === provider).payload.text,
      prompt
    )
    target.url = `${new URL(target.url).origin}${pathname}`
    runtimeMessages.fire(
      {
        action: "RESPONSE_DONE",
        provider,
        requestId: provider,
        workflowId: provider,
        payload: "新回复"
      },
      {
        tab: target,
        frameId: 0,
        documentId: documentFor(target.id),
        url: target.url
      }
    )
    assert.equal(resultFor(provider).data.pathname, pathname)
  }
  console.log(
    "智枢网页适配验证通过：连接探测、会话隔离、流式转发、取消和标签页关闭"
  )
} finally {
  bridge.close()
}
