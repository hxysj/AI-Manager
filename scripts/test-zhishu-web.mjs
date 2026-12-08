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
for (const personalTab of tabs) personalTab.windowId = 1
const sent = []
const created = []
const windows = []
const focused = []
let redirectNext
let unblockProbe
let holdProbe = false
const documentFor = (id) => `document-${id}`

function createTab({ url, active, windowId }) {
  const opened = {
    id: 20 + created.length,
    url: redirectNext || url,
    active,
    status: "complete",
    windowId
  }
  redirectNext = undefined
  created.push(opened)
  tabs.push(opened)
  return opened
}

globalThis.chrome = {
  runtime: { onMessage: runtimeMessages },
  windows: {
    create: async ({ url, focused }) => {
      const id = 2 + windows.length
      windows.push({ id, focused })
      return { id, tabs: [createTab({ url, active: true, windowId: id })] }
    },
    update: async () => {}
  },
  tabs: {
    ...tabEvents,
    query: async () => tabs,
    get: async (id) => tabs.find((item) => item.id === id),
    create: async (options) => createTab(options),
    update: async (id) => {
      focused.push(id)
    },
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
        sent.push({ ...message, tabId })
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
const ask = (id, params = {}) =>
  bridge.handle({
    id,
    method: "web-send",
    params: {
      provider: "chatgpt",
      taskId: id,
      text: "本地测试问题",
      ...params
    }
  })
const reply = (id, target, documentId, action, payload) =>
  runtimeMessages.fire(
    {
      action,
      provider: sent.find((message) => message.requestId === id)?.provider,
      requestId: id,
      workflowId: id,
      payload
    },
    { tab: target, frameId: 0, documentId, url: target.url }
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

  // 已有网页只用于状态检测，任务入口不可指定任意用户标签页。
  ask("wrong-conversation", { tabId: tab.id })
  await settled(() => resultFor("wrong-conversation"))
  assert.match(resultFor("wrong-conversation").error, /找不到本任务/)
  assert.equal(sent.length, 0)

  ask("question", { taskId: "group-1", startNew: true, tabId: tab.id })
  ask("second", { taskId: "group-1", startNew: true })
  await settled(() => sent.some((message) => message.requestId === "question"))
  await settled(() => sent.some((message) => message.requestId === "second"))
  const [task, otherTask] = created
  assert.equal(sent[0].tabId, task.id)
  assert.equal(sent[1].tabId, otherTask.id)
  assert.ok(sent[0].payload.requireEmptyThread)
  assert.equal(windows.length, 1)
  assert.equal(windows[0].focused, false)
  assert.equal(task.windowId, otherTask.windowId)
  assert.notEqual(task.windowId, tab.windowId)
  assert.equal(tab.url, "https://chatgpt.com/c/one")
  reply(
    "question",
    tab,
    documentFor(tab.id),
    "RESPONSE_DONE",
    "来自个人标签页的回复"
  )
  assert.equal(resultFor("question"), undefined)
  task.url = "https://chatgpt.com/c/task"
  otherTask.url = "https://chatgpt.com/c/second-task"
  reply("question", task, documentFor(task.id), "RESPONSE_CHUNK", "一部分回答")
  reply("question", task, documentFor(task.id), "RESPONSE_DONE", "完整回答")
  reply(
    "second",
    otherTask,
    documentFor(otherTask.id),
    "RESPONSE_DONE",
    "第二个独立回答"
  )
  assert.equal(
    output.find((value) => value.type === "web-progress").data.text,
    "一部分回答"
  )
  const session = resultFor("question").data.session
  assert.equal(session.pathname, "/c/task")
  assert.equal(session.tabId, task.id)
  assert.equal(session.windowId, task.windowId)
  assert.equal(resultFor("question").data.text, "完整回答")

  bridge.handle({
    id: "open-task",
    method: "web-open",
    params: { provider: "chatgpt", sessionId: session.sessionId }
  })
  await settled(() => resultFor("open-task"))
  assert.deepEqual(focused, [task.id])
  ask("followup", session)
  await settled(() => sent.some((message) => message.requestId === "followup"))
  assert.equal(sent.at(-1).tabId, task.id)
  assert.equal(sent.at(-1).payload.requireEmptyThread, false)
  reply("followup", task, documentFor(task.id), "RESPONSE_DONE", "追问回答")
  assert.equal(resultFor("followup").data.session.sessionId, session.sessionId)

  const originalWindow = task.windowId
  task.windowId = tab.windowId
  ask("moved", session)
  await settled(() => resultFor("moved"))
  assert.match(resultFor("moved").error, /移出智枢窗口/)
  task.windowId = originalWindow

  holdProbe = true
  ask("cancelled", { startNew: true })
  await settled(() => unblockProbe)
  assert.notEqual(created.at(-1).windowId, originalWindow)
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

  redirectNext = "https://chatgpt.com/c/old-thread"
  ask("redirect", { startNew: true })
  await settled(() => resultFor("redirect"))
  assert.match(resultFor("redirect").error, /已有对话/)
  assert.ok(!sent.some((message) => message.requestId === "redirect"))
  task.url = tab.url
  ask("switched", session)
  await settled(() => resultFor("switched"))
  assert.match(resultFor("switched").error, /会话已切换/)
  task.url = "https://chatgpt.com/c/task"
  ask("new-conversation", session)
  await settled(() =>
    sent.some((message) => message.requestId === "new-conversation")
  )
  tabEvents.onRemoved.fire(task.id)
  assert.match(resultFor("new-conversation").error, /标签页已关闭/)
  ask("closed", session)
  await settled(() => resultFor("closed"))
  assert.match(resultFor("closed").error, /找不到本任务/)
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
  for (const [provider, pathname] of [
    ["deepseek", "/a/chat/s/fixture"],
    ["doubao", "/chat/fixture"]
  ]) {
    ask(provider, { provider, taskId: "group-2", startNew: true, text: prompt })
    await settled(() => sent.some((item) => item.requestId === provider))
    const target = created.at(-1)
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
    assert.equal(resultFor(provider).data.session.pathname, pathname)
  }
  assert.equal(
    resultFor("deepseek").data.session.windowId,
    resultFor("doubao").data.session.windowId
  )
  assert.notEqual(resultFor("doubao").data.session.windowId, originalWindow)
  console.log(
    "智枢网页适配验证通过：独立任务窗口、会话隔离、个人标签页、流式转发和取消"
  )
} finally {
  bridge.close()
}
