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
const unownedTabs = new Set(tabs.map((item) => item.id))
const sessionStorage = {}
const localStorage = {}
const workspaceUrl = "chrome-extension://zhishu/workspace.html"
const loginStates = new Map()
const guestReadyTabs = new Set()
const requestSnapshots = new Map()
const sent = []
const created = []
const windows = []
const closedWindows = new Set()
const focused = []
const navigated = []
const documentVersions = new Map()
let redirectNext
let unblockProbe
let holdProbe = false
const documentFor = (id) => `document-${id}-${documentVersions.get(id) || 0}`

function navigateTab(tabId, url) {
  const target = tabs.find((item) => item.id === tabId)
  documentVersions.set(tabId, (documentVersions.get(tabId) || 0) + 1)
  tabEvents.onUpdated.fire(tabId, { status: "loading" })
  target.url = redirectNext || url || target.url
  redirectNext = undefined
  target.hasConversation = false
  navigated.push(tabId)
  return target
}

function createTab({ url, active, windowId }) {
  if (url === workspaceUrl) {
    const marker = {
      id: 100 + windowId,
      url,
      active,
      status: "complete",
      windowId
    }
    tabs.push(marker)
    return marker
  }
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
  runtime: { onMessage: runtimeMessages, getURL: () => workspaceUrl },
  storage: {
    local: {
      get: async (key) => ({ [key]: structuredClone(localStorage[key]) }),
      set: async (items) => Object.assign(localStorage, structuredClone(items))
    },
    session: {
      get: async (key) => ({ [key]: structuredClone(sessionStorage[key]) }),
      set: async (items) =>
        Object.assign(sessionStorage, structuredClone(items))
    }
  },
  windows: {
    create: async ({ url, focused }) => {
      const id = 2 + windows.length
      windows.push({ id, focused })
      return { id, tabs: [createTab({ url, active: true, windowId: id })] }
    },
    get: async (id, { populate }) => {
      assert.equal(populate, true)
      if (closedWindows.has(id)) throw new Error("窗口已关闭")
      assert.ok(windows.some((window) => window.id === id))
      return { id, tabs: tabs.filter((item) => item.windowId === id) }
    },
    update: async () => {}
  },
  tabs: {
    ...tabEvents,
    query: async ({ windowId, url }) => {
      if (url === workspaceUrl)
        return tabs.filter(
          (item) => item.url === url && !closedWindows.has(item.windowId)
        )
      assert.ok(Number.isInteger(windowId), "不得扫描整个 Chrome 配置")
      return tabs.filter((item) => item.windowId === windowId)
    },
    get: async (id) => tabs.find((item) => item.id === id),
    create: async (options) => createTab(options),
    update: async (id, { url, active }) => {
      if (active) focused.push(id)
      if (url) return navigateTab(id, url)
    },
    reload: async (id) => navigateTab(id),
    sendMessage: async (tabId, message, options) => {
      const target = tabs.find((item) => item.id === tabId)
      const documentId = documentFor(tabId)
      assert.equal(options.documentId, documentId)
      if (message.action === "CHECK_STATUS") {
        runtimeMessages.fire(
          {
            action: "STATUS_REPORT",
            provider: message.provider,
            payload: {
              loggedIn: loginStates.has(tabId) ? loginStates.get(tabId) : true,
              ...(guestReadyTabs.has(tabId) ? { guestReady: true } : {})
            }
          },
          { tab: target, frameId: 0, documentId, url: target.url }
        )
        if (message.provider === "deepseek")
          return (
            target.deepSeekStatusReply ?? {
              ok: true,
              supportsDeepSeekModes: true
            }
          )
        if (message.provider === "doubao")
          return (
            target.doubaoStatusReply ?? {
              ok: true,
              supportsDoubaoMode: true
            }
          )
      } else if (message.action === "CHECK_COMPOSER") {
        return {
          ok: true,
          busy: Boolean(target.busy),
          hasDraft: Boolean(target.hasDraft),
          hasConversation: Boolean(target.hasConversation)
        }
      } else if (message.action === "QUERY_PROVIDER_REQUEST_STATE") {
        return requestSnapshots.get(message.requestId)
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
      assert.ok(
        !unownedTabs.has(target.tabId),
        "智枢不得探测用户自己打开的标签页"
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
const port = { postMessage: (value) => output.push(value) }
let bridge = attachZhishuWeb(port)
const settled = async (predicate) => {
  for (let index = 0; index < 80 && !predicate(); index += 1) {
    await new Promise((resolve) => setTimeout(resolve, 2))
  }
  assert.ok(predicate())
}
const resultFor = (id) =>
  output.find((value) => value.type === "web-result" && value.id === id)
const open = (id, provider, options) =>
  bridge.handle({ id, method: "web-open", params: { provider, ...options } })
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
const reply = (id, target, documentId, action, payload, extra = {}) =>
  runtimeMessages.fire(
    {
      action,
      provider: sent.find((message) => message.requestId === id)?.provider,
      requestId: id,
      workflowId: id,
      payload,
      ...extra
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
    id: "without-window",
    method: "web-status",
    params: { members: scope, availabilityOnly: true }
  })
  await settled(() => resultFor("without-window"))
  assert.ok(
    resultFor("without-window").data.every((item) => item.status === "closed")
  )
  assert.equal(windows.length, 0)
  ask("without-connection", { startNew: true })
  await settled(() => resultFor("without-connection"))
  assert.match(resultFor("without-connection").error, /通政司/)
  assert.equal(windows.length, 0)
  open("open-chatgpt", "chatgpt")
  open("open-deepseek", "deepseek")
  open("open-doubao", "doubao")
  await settled(() => resultFor("open-doubao"))
  const [connectionChat, connectionDeepseek, connectionDoubao] = created
  assert.equal(windows.length, 1)
  const connectionWindow = windows[0].id
  assert.equal(windows[0].focused, true)
  assert.ok(created.every((item) => item.windowId === connectionWindow))
  assert.equal(created.length, 3, "只打开请求的站点")
  assert.notEqual(connectionWindow, tab.windowId)
  assert.equal(resultFor("open-chatgpt").data.tabId, connectionChat.id)
  assert.equal(resultFor("open-deepseek").data.tabId, connectionDeepseek.id)
  bridge.close()
  bridge = attachZhishuWeb(port)
  bridge.handle({ id: "recorded-window", method: "web-window" })
  await settled(() => resultFor("recorded-window"))
  assert.equal(resultFor("recorded-window").data, true)

  open("reuse", "chatgpt")
  await settled(() => resultFor("reuse"))
  assert.equal(resultFor("reuse").data.tabId, connectionChat.id)
  assert.deepEqual(focused.splice(0), [connectionChat.id])
  open("ignore-personal", "chatgpt", { tabId: tab.id })
  await settled(() => resultFor("ignore-personal"))
  const connectionChatTwo = created.at(-1)
  assert.equal(resultFor("ignore-personal").data.tabId, connectionChatTwo.id)
  assert.equal(connectionChatTwo.windowId, connectionWindow)
  assert.notEqual(connectionChatTwo.id, tab.id)
  // 即使手动将其他站点移入连接窗口，也不会自动纳入检测。
  otherProvider.windowId = connectionWindow
  bridge.handle({
    id: "status",
    method: "web-status",
    params: {
      members: [
        { ...scope[0], tabId: connectionChat.id },
        scope[1],
        scope[2],
        { id: "manual", provider: "claude", tabId: otherProvider.id }
      ]
    }
  })
  await settled(() => resultFor("status"))
  assert.deepEqual(
    resultFor("status").data.map((item) => [
      item.memberId,
      item.status,
      item.tabId
    ]),
    [
      ["chair", "ready", connectionChat.id],
      ["critic", "ready", connectionChatTwo.id],
      ["planner", "closed", undefined],
      ["manual", "closed", undefined]
    ]
  )

  // 同一站点只汇总智枢登记的页面，个人窗口中的登录状态不参与。
  loginStates.set(connectionChat.id, false)
  loginStates.set(connectionDeepseek.id, null)
  loginStates.set(connectionDoubao.id, false)
  bridge.handle({
    id: "availability",
    method: "web-status",
    params: {
      availabilityOnly: true,
      members: ["chatgpt", "deepseek", "doubao", "grok"].map((provider) => ({
        id: provider,
        provider
      }))
    }
  })
  await settled(() => resultFor("availability"))
  assert.deepEqual(resultFor("availability").data, [
    {
      memberId: "chatgpt",
      provider: "chatgpt",
      status: "ready",
      workspaceProtocol: 2,
      deliberationProtocol: 3
    },
    {
      memberId: "deepseek",
      provider: "deepseek",
      status: "checking",
      workspaceProtocol: 2,
      deliberationProtocol: 3
    },
    {
      memberId: "doubao",
      provider: "doubao",
      status: "login-required",
      workspaceProtocol: 2,
      deliberationProtocol: 3
    },
    {
      memberId: "grok",
      provider: "grok",
      status: "closed",
      workspaceProtocol: 2,
      deliberationProtocol: 3
    }
  ])
  // 豆包访客虽然未登录，但输入框可用时仍应允许智枢发送。
  guestReadyTabs.add(connectionDoubao.id)
  bridge.handle({
    id: "doubao-guest-availability",
    method: "web-status",
    params: {
      availabilityOnly: true,
      members: [{ id: "doubao", provider: "doubao" }]
    }
  })
  await settled(() => resultFor("doubao-guest-availability"))
  assert.equal(resultFor("doubao-guest-availability").data[0].status, "ready")
  guestReadyTabs.delete(connectionDoubao.id)
  loginStates.clear()

  // 追问必须绑定智枢任务，不能传入个人标签页。
  ask("wrong-conversation", { tabId: tab.id })
  await settled(() => resultFor("wrong-conversation"))
  assert.match(resultFor("wrong-conversation").error, /找不到本任务/)
  assert.equal(sent.length, 0)

  connectionChat.url = "https://chatgpt.com/c/older"
  connectionChat.hasDraft = true
  redirectNext = "https://chatgpt.com/c/old-thread"
  ask("redirect", { startNew: true, tabId: connectionChat.id })
  await settled(() => resultFor("redirect"))
  assert.match(resultFor("redirect").error, /已有对话/)
  assert.ok(!sent.some((message) => message.requestId === "redirect"))
  assert.deepEqual(navigated, [connectionChat.id])

  const connectionTabCount = created.length
  ask("question", { taskId: "group-1", startNew: true, tabId: tab.id })
  ask("second", {
    taskId: "group-1",
    startNew: true,
    mode: "council",
    role: "chair"
  })
  ask("third", {
    taskId: "group-1",
    startNew: true,
    mode: "council",
    role: "planner"
  })
  await settled(() => sent.some((message) => message.requestId === "question"))
  await settled(() => sent.some((message) => message.requestId === "second"))
  await settled(() => sent.some((message) => message.requestId === "third"))
  const task = connectionChat
  const otherTask = connectionChatTwo
  const [thirdTask] = created.slice(connectionTabCount)
  assert.equal(
    sent.find((message) => message.requestId === "question").tabId,
    task.id
  )
  assert.equal(
    sent.find((message) => message.requestId === "second").tabId,
    otherTask.id
  )
  assert.equal(
    sent.find((message) => message.requestId === "third").tabId,
    thirdTask.id
  )
  assert.equal(created.length, connectionTabCount + 1)
  assert.ok(sent[0].payload.requireEmptyThread)
  assert.equal(windows.length, 1)
  assert.equal(task.windowId, otherTask.windowId)
  assert.equal(thirdTask.windowId, connectionWindow)
  assert.equal(task.windowId, connectionWindow)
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
  tabEvents.onUpdated.fire(task.id, { status: "loading", url: task.url }, task)
  tabEvents.onUpdated.fire(task.id, { status: "complete" }, task)
  await new Promise((resolve) => setTimeout(resolve, 0))
  assert.equal(
    resultFor("question"),
    undefined,
    "站内切换地址时继续接收同文档回复"
  )
  reply("question", task, documentFor(task.id), "RESPONSE_CHUNK", "一部分回答")
  reply("question", task, documentFor(task.id), "RESPONSE_DONE", "完整回答")
  reply(
    "second",
    otherTask,
    documentFor(otherTask.id),
    "RESPONSE_DONE",
    "第二个独立回答"
  )
  thirdTask.url = "https://chatgpt.com/c/third-task"
  reply(
    "third",
    thirdTask,
    documentFor(thirdTask.id),
    "RESPONSE_DONE",
    "第三个独立回答"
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

  const thirdSession = resultFor("third").data.session
  ask("interrupted-by-reload", thirdSession)
  await settled(() =>
    sent.some((item) => item.requestId === "interrupted-by-reload")
  )
  documentVersions.set(thirdTask.id, 1)
  tabEvents.onUpdated.fire(thirdTask.id, { status: "complete" }, thirdTask)
  await settled(() => resultFor("interrupted-by-reload"))
  assert.match(resultFor("interrupted-by-reload").error, /重新加载/)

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

  const navigationCount = navigated.length
  ask("continued-consultation", {
    startNew: true,
    mode: "consultation",
    tabId: otherTask.id
  })
  await settled(() =>
    sent.some((message) => message.requestId === "continued-consultation")
  )
  assert.equal(sent.at(-1).tabId, task.id)
  assert.equal(sent.at(-1).payload.requireEmptyThread, false)
  assert.equal(navigated.length, navigationCount)
  assert.equal(created.length, connectionTabCount + 1)
  reply(
    "continued-consultation",
    task,
    documentFor(task.id),
    "RESPONSE_DONE",
    "继续咨询"
  )
  assert.equal(
    resultFor("continued-consultation").data.session.sessionId,
    session.sessionId
  )

  const originalWindow = task.windowId
  task.windowId = tab.windowId
  ask("moved", session)
  await settled(() => resultFor("moved"))
  assert.match(resultFor("moved").error, /移出智枢窗口/)
  task.windowId = originalWindow

  holdProbe = true
  ask("cancelled", { startNew: true })
  await settled(() => unblockProbe)
  assert.equal(windows.length, 1)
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

  // 政事堂以官职区分网页。同一官职开始新议题时沿用已有会话。
  ask("reuse-open-tab", {
    startNew: true,
    mode: "council",
    role: "chair",
    tabId: task.id
  })
  await settled(() =>
    sent.some((message) => message.requestId === "reuse-open-tab")
  )
  assert.equal(sent.at(-1).tabId, otherTask.id)
  assert.equal(otherTask.url, "https://chatgpt.com/c/second-task")
  assert.equal(sent.at(-1).payload.requireEmptyThread, false)
  assert.equal(windows.length, 1)
  reply(
    "reuse-open-tab",
    otherTask,
    documentFor(otherTask.id),
    "RESPONSE_DONE",
    "新咨询回答"
  )
  const reusedSession = resultFor("reuse-open-tab").data.session
  const member = { ...scope[1], ...reusedSession }
  bridge.handle({
    id: "task-status",
    method: "web-status",
    params: { members: [member] }
  })
  await settled(() => resultFor("task-status"))
  assert.equal(resultFor("task-status").data[0].tabId, otherTask.id)
  // 同一组织的第六位成员也应收到状态，两家新站点必须保留原文并返回实际会话路径。
  const members = [
    ...scope,
    { id: "fourth", provider: "gemini" },
    { id: "fifth", provider: "deepseek" },
    { id: "sixth", provider: "doubao" },
    { id: "seventh", provider: "grok" },
    { id: "eighth", provider: "grok" },
    { id: "ninth", provider: "grok" }
  ]
  bridge.handle({ id: "six", method: "web-status", params: { members } })
  await settled(() => resultFor("six"))
  assert.equal(resultFor("six").data.length, 9)
  assert.equal(resultFor("six").data.at(-1).memberId, "ninth")
  assert.equal(resultFor("six").data[5].tabId, connectionDoubao.id)
  connectionChat.windowId = tab.windowId
  connectionChatTwo.windowId = tab.windowId
  thirdTask.windowId = tab.windowId
  unownedTabs.add(connectionChat.id).add(connectionChatTwo.id).add(thirdTask.id)
  bridge.handle({
    id: "connection-tab-moved",
    method: "web-status",
    params: { members: [scope[0]], availabilityOnly: true }
  })
  await settled(() => resultFor("connection-tab-moved"))
  assert.equal(resultFor("connection-tab-moved").data[0].status, "closed")

  closedWindows.add(connectionWindow)
  ask("closed-window", { provider: "doubao", startNew: true })
  await settled(() => resultFor("closed-window"))
  assert.match(resultFor("closed-window").error, /通政司/)
  assert.equal(windows.length, 1)
  open("reopen-connection", "grok")
  await settled(() => resultFor("reopen-connection"))
  const reopened = created.at(-1)
  assert.equal(resultFor("reopen-connection").data.tabId, reopened.id)
  assert.notEqual(reopened.windowId, connectionWindow)
  assert.equal(reopened.url, "https://grok.com/")
  const prompt = "  第一行\n\n    带缩进的第三行  "
  for (const [provider, pathname] of [
    ["deepseek", "/a/chat/s/fixture"],
    ["doubao", "/chat/fixture"],
    ["kimi", "/chat/fixture"]
  ]) {
    open(`open-again-${provider}`, provider)
    await settled(() => resultFor(`open-again-${provider}`))
    const target = created.at(-1)
    if (provider === "kimi") target.url += "?chat_enter_method=new_chat"
    const initialUrl = target.url
    if (provider === "deepseek") {
      // 旧标签页的脚本支持发送前同步，使用早期字段报告能力。
      target.deepSeekStatusReply = { ok: true, deepSeekModes: {} }
      const priorMessages = sent.length
      bridge.handle({
        id: "deepseek-availability",
        method: "web-status",
        params: {
          availabilityOnly: true,
          members: [{ id: provider, provider }]
        }
      })
      await settled(() => resultFor("deepseek-availability"))
      const state = resultFor("deepseek-availability").data[0]
      assert.equal(state.status, "ready")
      assert.equal(Object.hasOwn(state, "deepSeekModes"), false)
      assert.equal(sent.length, priorMessages)
    }
    const deepSeekModes = { deepThinking: true, smartSearch: false }
    ask(provider, {
      provider,
      taskId: "group-2",
      startNew: true,
      text: prompt,
      deepSeekModes,
      ...(provider === "doubao" ? { doubaoMode: "expert" } : {})
    })
    await settled(
      () =>
        resultFor(provider) || sent.some((item) => item.requestId === provider)
    )
    assert.equal(resultFor(provider)?.error, undefined)
    assert.equal(
      sent.find((item) => item.requestId === provider).payload.text,
      prompt
    )
    assert.deepEqual(
      sent.find((item) => item.requestId === provider).payload.deepSeekModes,
      provider === "deepseek" ? deepSeekModes : undefined
    )
    assert.equal(
      sent.find((item) => item.requestId === provider).payload.doubaoMode,
      provider === "doubao" ? "expert" : undefined
    )
    if (provider === "kimi")
      assert.equal(target.url, initialUrl, "Kimi 带新建参数的首页应直接发送")
    if (provider === "doubao") {
      // 会话地址尚未切换时，桌面先收到提交状态和本轮正文。
      const documentId = documentFor(target.id)
      reply(provider, target, documentId, "PROVIDER_REQUEST_STATE", {
        state: "submission_pending",
        submission: "uncertain"
      })
      reply(provider, target, documentId, "PROVIDER_REQUEST_STATE", {
        state: "submission_accepted",
        submission: "submitted"
      })
      reply(provider, target, documentId, "RESPONSE_CHUNK", "首页首段")
      assert.deepEqual(
        output
          .filter(
            (event) => event.type === "web-progress" && event.id === provider
          )
          .map(({ data }) => data.submission ?? data.text),
        ["uncertain", "submitted", "首页首段"]
      )
      target.url = `${new URL(target.url).origin}/chat/local_${provider}-temporary`
      reply(provider, target, documentId, "RESPONSE_CHUNK", "临时路径正文")
      assert.equal(output.at(-1).data.text, "临时路径正文")
    }
    target.url = `${new URL(target.url).origin}${pathname}`
    if (provider === "doubao") {
      reply(
        provider,
        target,
        documentFor(target.id),
        "RESPONSE_CHUNK",
        "新会话正文"
      )
      reply(
        provider,
        { ...target, url: `${new URL(target.url).origin}/chat/unrelated` },
        documentFor(target.id),
        "RESPONSE_CHUNK",
        "其他会话正文"
      )
      assert.equal(output.at(-1).data.text, "新会话正文")
    }
    if (provider === "kimi") {
      // 同一文档完成站内地址交接时，按内容脚本发出的正式地址转发正文。
      runtimeMessages.fire(
        {
          action: "RESPONSE_CHUNK",
          provider,
          requestId: provider,
          workflowId: provider,
          payload: "正式路径正文",
          pageUrl: target.url
        },
        {
          tab: target,
          frameId: 0,
          documentId: documentFor(target.id),
          url: initialUrl
        }
      )
      assert.equal(
        output.find(
          (event) => event.type === "web-progress" && event.id === provider
        )?.data.text,
        "正式路径正文"
      )
    }
    runtimeMessages.fire(
      {
        action: "RESPONSE_DONE",
        provider,
        requestId: provider,
        workflowId: provider,
        payload: "新回复",
        ...(provider === "kimi"
          ? { thinking: "网页公开思考", pageUrl: target.url }
          : {})
      },
      {
        tab: target,
        frameId: 0,
        documentId: documentFor(target.id),
        url: provider === "kimi" ? initialUrl : target.url
      }
    )
    assert.equal(resultFor(provider).data.session.pathname, pathname)
    if (provider === "kimi") {
      assert.equal(resultFor(provider).data.text, "新回复")
      assert.equal(resultFor(provider).data.thinking, "网页公开思考")
      target.url = `${new URL(target.url).origin}/chat/history`
      bridge.handle({
        id: "kimi-history",
        method: "web-status",
        params: { members: [{ id: "kimi", provider }] }
      })
      await settled(() => resultFor("kimi-history"))
      assert.notEqual(resultFor("kimi-history").data[0].status, "ready")
    }
  }
  assert.equal(
    resultFor("deepseek").data.session.windowId,
    resultFor("doubao").data.session.windowId
  )
  assert.notEqual(resultFor("doubao").data.session.windowId, originalWindow)
  assert.equal(resultFor("doubao").data.session.windowId, reopened.windowId)

  const doubaoSession = resultFor("doubao").data.session
  const doubaoTab = tabs.find((item) => item.id === doubaoSession.tabId)
  const nativeSetTimeout = globalThis.setTimeout
  for (const [id, snapshot] of [
    ["doubao-latest", { pageUrl: doubaoTab.url, response: "删减后的正文" }],
    [
      "doubao-moved",
      { pageUrl: "https://www.doubao.com/chat/another", response: "其他会话" }
    ]
  ]) {
    let expire
    // 手动触发任务上限，验证复读和缓存都只能归属本轮。
    globalThis.setTimeout = (callback, ms, ...args) => {
      if (ms === 600000) expire = callback
      return nativeSetTimeout(callback, ms, ...args)
    }
    try {
      ask(id, { ...doubaoSession, provider: "doubao" })
      await settled(() => sent.some((item) => item.requestId === id))
    } finally {
      globalThis.setTimeout = nativeSetTimeout
    }
    reply(
      id,
      doubaoTab,
      documentFor(doubaoTab.id),
      "RESPONSE_CHUNK",
      "带暂存片段的较长正文"
    )
    requestSnapshots.set(id, {
      ...snapshot,
      submission: "submitted",
      thinking: "公开步骤"
    })
    assert.equal(typeof expire, "function")
    expire()
    await settled(() => resultFor(id))
    const result = resultFor(id).data
    assert.equal(result.completionUnconfirmed, true)
    assert.equal(result.session.pathname, "/chat/fixture")
    assert.equal(
      result.text,
      id === "doubao-latest" ? "删减后的正文" : "带暂存片段的较长正文"
    )
    assert.equal(
      result.thinking,
      id === "doubao-latest" ? "公开步骤" : undefined
    )
    assert.equal(
      sent.filter(
        (item) => item.requestId === id && item.action === "SEND_MESSAGE"
      ).length,
      1
    )
  }
  for (const [id, submission, responseState] of [
    ["doubao-confirmed-no-body", "submitted", "body_unavailable"],
    ["doubao-unconfirmed", "uncertain", "turn_unconfirmed"]
  ]) {
    // 到期复读无返回时也要沿用后台已经收到的提交证据。
    let expire
    globalThis.setTimeout = (callback, ms, ...args) => {
      if (ms === 600000) expire = callback
      return nativeSetTimeout(callback, ms, ...args)
    }
    try {
      ask(id, { ...doubaoSession, provider: "doubao" })
      await settled(() => sent.some((item) => item.requestId === id))
    } finally {
      globalThis.setTimeout = nativeSetTimeout
    }
    reply(id, doubaoTab, documentFor(doubaoTab.id), "PROVIDER_REQUEST_STATE", {
      state:
        submission === "submitted"
          ? "submission_accepted"
          : "submission_pending",
      submission
    })
    assert.equal(typeof expire, "function")
    expire()
    await settled(() => resultFor(id))
    assert.equal(resultFor(id).data.text, "")
    assert.equal(resultFor(id).data.responseState, responseState)
    assert.equal(
      sent.filter(
        (item) => item.requestId === id && item.action === "SEND_MESSAGE"
      ).length,
      1
    )
  }
  ask("doubao-reload", { ...doubaoSession, provider: "doubao" })
  await settled(() => sent.some((item) => item.requestId === "doubao-reload"))
  const beforeReload = documentFor(doubaoTab.id)
  runtimeMessages.fire(
    {
      action: "RESPONSE_CHUNK",
      provider: "doubao",
      requestId: "doubao-reload",
      workflowId: "doubao-reload",
      payload: "刷新前的正文",
      turnLocator: "1:123",
      responseState: "in_progress"
    },
    { tab: doubaoTab, frameId: 0, documentId: beforeReload, url: doubaoTab.url }
  )
  navigateTab(doubaoTab.id)
  tabEvents.onUpdated.fire(doubaoTab.id, { status: "complete" }, doubaoTab)
  await settled(() => sent.some((item) => item.action === "RESUME_RESPONSE"))
  const resumed = sent.find((item) => item.action === "RESUME_RESPONSE")
  assert.equal(resumed.payload.pathname, "/chat/fixture")
  assert.equal(resumed.payload.turnLocator, "1:123")
  assert.equal(
    sent.filter(
      (item) =>
        item.requestId === "doubao-reload" && item.action === "SEND_MESSAGE"
    ).length,
    1
  )
  assert.equal(resultFor("doubao-reload"), undefined)
  reply(
    "doubao-reload",
    doubaoTab,
    beforeReload,
    "RESPONSE_CHUNK",
    "旧文档重复事件"
  )
  reply(
    "doubao-reload",
    doubaoTab,
    documentFor(doubaoTab.id),
    "RESPONSE_CHUNK",
    "恢复后的正文"
  )
  assert.equal(
    output
      .filter(
        (item) => item.type === "web-progress" && item.id === "doubao-reload"
      )
      .at(-1).data.text,
    "恢复后的正文"
  )
  assert.ok(output.every((item) => item.data?.text !== "旧文档重复事件"))
  reply(
    "doubao-reload",
    doubaoTab,
    documentFor(doubaoTab.id),
    "RESPONSE_DONE",
    "最后正文"
  )
  assert.equal(resultFor("doubao-reload").data.text, "最后正文")
  // V3 长回答跨帧完整返回，席位在同一议题内复用，新议题打开空白会话。
  const chairRequest = { mode: "council", role: "chair", councilProtocol: 3 }
  open("v3-open", "chatgpt")
  await settled(() => resultFor("v3-open"))
  assert.ok(resultFor("v3-open").data)
  ask("v3-host", { ...chairRequest, taskId: "v3-task", startNew: true })
  await settled(
    () =>
      resultFor("v3-host") ||
      sent.some((message) => message.requestId === "v3-host")
  )
  assert.equal(resultFor("v3-host"), undefined)
  const start = sent.find((message) => message.requestId === "v3-host")
  assert.equal(start.payload.requireEmptyThread, true)
  const hostTab = created.find((item) => item.id === start.tabId)
  hostTab.url = "https://chatgpt.com/c/v3-fixture"
  const longReply = "# 原始回答\n\n" + '🦊 "行"\n'.repeat(8000)
  reply("v3-host", hostTab, documentFor(hostTab.id), "RESPONSE_DONE", longReply)
  const parts = output.filter(
    (message) => message.id === "v3-host" && message.type === "web-result-part"
  )
  assert.ok(parts.length > 1)
  assert.ok(parts.at(-1).last)
  const v3Reply = JSON.parse(parts.map((part) => part.text).join(""))
  assert.equal(v3Reply.data.text, longReply)
  assert.equal(v3Reply.data.truncated, false)
  ask("v3-followup", { ...chairRequest, ...v3Reply.data.session })
  await settled(() =>
    sent.some((message) => message.requestId === "v3-followup")
  )
  const followup = sent.find((message) => message.requestId === "v3-followup")
  assert.equal(followup.tabId, hostTab.id)
  assert.equal(followup.payload.requireEmptyThread, false)
  const literalError = "[Error: 此处是官员回复中的示例]"
  reply(
    "v3-followup",
    hostTab,
    documentFor(hostTab.id),
    "RESPONSE_DONE",
    literalError
  )
  assert.equal(resultFor("v3-followup").data.text, literalError)
  ask("v3-new", { ...chairRequest, taskId: "v3-next", startNew: true })
  await settled(() => sent.some((message) => message.requestId === "v3-new"))
  const next = sent.find((message) => message.requestId === "v3-new")
  assert.equal(next.tabId, hostTab.id)
  assert.equal(next.payload.requireEmptyThread, true)
  reply("v3-new", hostTab, documentFor(hostTab.id), "RESPONSE_DONE", "新议题")
  assert.equal(resultFor("v3-new").data.text, "新议题")

  // 同模型兼任时，各席位的首次发送、模式配置和后续会话相互独立。
  const deepSeekSeats = [
    ["chair", { deepThinking: true, smartSearch: false }],
    ["critic", { deepThinking: false, smartSearch: true }],
    ["planner", { deepThinking: false, smartSearch: false }]
  ]
  for (const [role, deepSeekModes] of deepSeekSeats)
    ask(`deepseek-${role}`, {
      ...chairRequest,
      role,
      provider: "deepseek",
      taskId: "deepseek-council",
      startNew: true,
      deepSeekModes
    })
  await settled(() =>
    deepSeekSeats.every(([role]) =>
      sent.some(({ requestId }) => requestId === `deepseek-${role}`)
    )
  )
  const deepSeekTabs = new Set()
  for (const [role, deepSeekModes] of deepSeekSeats) {
    const id = `deepseek-${role}`
    const request = sent.find(({ requestId }) => requestId === id)
    const taskTab = tabs.find(({ id }) => id === request.tabId)
    deepSeekTabs.add(taskTab.id)
    assert.deepEqual(request.payload.deepSeekModes, deepSeekModes)
    taskTab.url = `https://chat.deepseek.com/a/chat/s/${id}`
    reply(id, taskTab, documentFor(taskTab.id), "RESPONSE_DONE", "席位答复")
    assert.equal(resultFor(id).data.session.tabId, taskTab.id)
  }
  assert.equal(deepSeekTabs.size, deepSeekSeats.length)

  // 同一网页服务的不同档案独立占用标签，正式地址出现后才能保存会话 ID。
  const savedRecord = {
    recordId: "archive-a",
    taskId: "archive-task",
    mode: "council",
    role: "chair",
    councilProtocol: 3,
    provider: "deepseek"
  }
  ask("archive-in-flight", { ...savedRecord, startNew: true })
  await settled(() =>
    sent.some(({ requestId }) => requestId === "archive-in-flight")
  )
  const archivedRequest = sent.find(
    ({ requestId }) => requestId === "archive-in-flight"
  )
  const closedTab = tabs.find(({ id }) => id === archivedRequest.tabId)
  const closedDocument = documentFor(closedTab.id)
  reply(
    "archive-in-flight",
    closedTab,
    closedDocument,
    "PROVIDER_REQUEST_STATE",
    {
      state: "submission_pending",
      submission: "uncertain"
    }
  )
  const progressSession = () =>
    output.findLast(
      ({ type, id, data }) =>
        type === "web-progress" && id === "archive-in-flight" && data.session
    )?.data.session
  assert.equal(progressSession(), undefined)
  closedTab.url = "https://chat.deepseek.com/a/chat/s/archive-conversation"
  runtimeMessages.fire(
    {
      action: "PROVIDER_REQUEST_STATE",
      provider: "deepseek",
      requestId: "archive-in-flight",
      workflowId: "archive-in-flight",
      turnLocator: "-2:2",
      payload: { state: "submission_accepted", submission: "submitted" }
    },
    {
      tab: closedTab,
      frameId: 0,
      documentId: closedDocument,
      url: closedTab.url
    }
  )
  assert.equal(progressSession()?.conversationId, "archive-conversation")
  tabs.splice(tabs.indexOf(closedTab), 1)
  tabEvents.onRemoved.fire(closedTab.id)
  await settled(() =>
    sent.some(
      ({ action, requestId }) =>
        action === "RESUME_RESPONSE" && requestId === "archive-in-flight"
    )
  )
  const restoredTab = tabs.find(({ id }) => id === progressSession().tabId)
  assert.notEqual(restoredTab.id, closedTab.id)
  assert.equal(restoredTab.url, closedTab.url)
  assert.equal(
    sent.filter(
      ({ action, requestId }) =>
        action === "SEND_MESSAGE" && requestId === "archive-in-flight"
    ).length,
    1
  )
  reply(
    "archive-in-flight",
    restoredTab,
    documentFor(restoredTab.id),
    "RESPONSE_DONE",
    "恢复本轮"
  )
  const archiveSession = resultFor("archive-in-flight").data.session
  assert.equal(archiveSession.sessionId, "archive-in-flight")
  assert.equal(archiveSession.tabId, restoredTab.id)
  open("archive-reopen", "deepseek", { ...savedRecord, ...archiveSession })
  await settled(() => resultFor("archive-reopen"))
  assert.equal(resultFor("archive-reopen").data.tabId, restoredTab.id)

  // 原标签被关闭后，即使再次接入桥接，也能从档案中的正式地址续问。
  tabs.splice(tabs.indexOf(restoredTab), 1)
  tabEvents.onRemoved.fire(restoredTab.id)
  ask("archive-followup", { ...savedRecord, ...archiveSession })
  await settled(() =>
    sent.some(({ requestId }) => requestId === "archive-followup")
  )
  const archivalFollowup = sent.find(
    ({ requestId }) => requestId === "archive-followup"
  )
  const reopenedTab = tabs.find(({ id }) => id === archivalFollowup.tabId)
  assert.notEqual(reopenedTab.id, restoredTab.id)
  assert.equal(reopenedTab.url, closedTab.url)
  assert.equal(archivalFollowup.payload.requireEmptyThread, false)
  reply(
    "archive-followup",
    reopenedTab,
    documentFor(reopenedTab.id),
    "RESPONSE_DONE",
    "史馆追问"
  )
  assert.equal(
    resultFor("archive-followup").data.session.conversationId,
    "archive-conversation"
  )

  ask("archive-other", {
    ...savedRecord,
    recordId: "archive-b",
    taskId: "archive-other",
    startNew: true
  })
  await settled(() =>
    sent.some(({ requestId }) => requestId === "archive-other")
  )
  const otherArchiveTab = tabs.find(
    ({ id }) =>
      id === sent.find(({ requestId }) => requestId === "archive-other").tabId
  )
  assert.notEqual(otherArchiveTab.id, reopenedTab.id)
  tabs.splice(tabs.indexOf(otherArchiveTab), 1)
  tabEvents.onRemoved.fire(otherArchiveTab.id)
  assert.match(resultFor("archive-other").error, /标签页已关闭/)
  assert.ok(
    !sent.some(
      ({ requestId, action }) =>
        requestId === "archive-other" && action === "RESUME_RESPONSE"
    )
  )

  // 只有正式会话路径才是网页 ID；local_* 临时路由和查询参数都不参与匹配。
  const conversationCases = [
    ["deepseek", "https://chat.deepseek.com/a/chat/s/ds-room", "ds-room"],
    ["doubao", "https://www.doubao.com/chat/38459539", "38459539"],
    ["doubao", "https://www.doubao.com/chat/local_temporary", undefined],
    ["chatgpt", "https://chatgpt.com/c/gpt-room", "gpt-room"],
    ["gemini", "https://gemini.google.com/u/0/app/184fbcc5", "184fbcc5"],
    ["grok", "https://grok.com/c/grok-room?rid=test-request", "grok-room"],
    [
      "kimi",
      "https://www.kimi.com/chat/kimi-room?chat_enter_method=home",
      "kimi-room"
    ]
  ]
  for (const [
    index,
    [provider, url, conversationId]
  ] of conversationCases.entries()) {
    const recordId = `route-record-${provider}-${index}`
    const id = `route-${provider}-${index}`
    open(`open-${recordId}`, provider)
    await settled(() => resultFor(`open-${recordId}`))
    ask(id, { provider, recordId, taskId: id, startNew: true })
    await settled(
      () => resultFor(id) || sent.some(({ requestId }) => requestId === id)
    )
    assert.equal(resultFor(id)?.error, undefined)
    const request = sent.find(({ requestId }) => requestId === id)
    const target = tabs.find(({ id }) => id === request.tabId)
    assert.equal(
      output.find(({ id, data }) => id === request.requestId && data?.session),
      undefined
    )
    target.url = url
    const completionUnconfirmed = provider === "grok"
    reply(
      id,
      target,
      documentFor(target.id),
      "RESPONSE_DONE",
      "答复",
      completionUnconfirmed ? { completionUnconfirmed: true } : {}
    )
    const { session } = resultFor(id).data
    assert.equal(resultFor(id).data.completionUnconfirmed, completionUnconfirmed ? true : undefined)
    if (provider === "grok")
      assert.equal(resultFor(id).data.responseState, "completion_unconfirmed")
    assert.equal(session.recordId, recordId)
    assert.equal(session.conversationId, conversationId)
    assert.equal(session.pathname, new URL(url).pathname)
    assert.equal(session.origin, new URL(url).origin)
  }

  console.log(
    "智枢网页适配验证通过：勾选打开、连接窗口复用与重建、标签页隔离、流式转发和取消"
  )
} finally {
  bridge.close()
}
