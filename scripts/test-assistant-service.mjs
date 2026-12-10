import assert from "node:assert/strict"
import { spawn } from "node:child_process"
import { once } from "node:events"
import { cp, mkdtemp, rm } from "node:fs/promises"
import { createServer } from "node:http"
import { tmpdir } from "node:os"
import { dirname, join, resolve } from "node:path"
import { createInterface } from "node:readline"
import { randomUUID } from "node:crypto"
import modules from "../src-tauri/node/assistant-tools/modules.json" with { type: "json" }
import catalog from "../src-tauri/node/assistant-tools/catalog.json" with { type: "json" }
import { moduleTools } from "../src-tauri/node/assistant-tools/app-api.mjs"

// 不访问外部网络，验证后台日历查询与页面共用公共补班、自定义调休和请假规则。
const originalFetch = globalThis.fetch
globalThis.fetch = async () => ({
  ok: true,
  json: async () => ({
    year: 2026,
    days: [{ date: "2026-10-10", name: "国庆节", isOffDay: false }]
  })
})
try {
  const calendar = moduleTools.find((tool) => tool.id === "app_calendar")
  const startDate = "2026-10-10"
  const leave = {
    kind: "leave",
    repeat: "once",
    enabled: true,
    startDate,
    startTime: "14:00",
    endTime: "17:00"
  }
  const weekend = {
    kind: "rest",
    repeat: "weekly",
    enabled: true,
    weekdays: [5],
    priority: 99
  }
  const makeup = {
    kind: "makeup",
    workStatus: "rest",
    repeat: "once",
    enabled: true,
    startDate
  }
  const input = { action: "day", payload: { date: startDate } }
  const rules = [leave, weekend]
  async function readRules(name, args) {
    assert.equal(name, "app_calendar")
    assert.equal(args.action, "calendar-rule-list")
    return { rules }
  }
  const publicDay = await calendar.execute(input, readRules)
  assert.equal(publicDay.schedule.kind, "workday")
  assert.equal(publicDay.leaves[0].timeLabel, "14:00–17:00")
  assert.ok(
    publicDay.lunar && publicDay.suitable.length && publicDay.unsuitable.length
  )
  rules.push(makeup)
  const customDay = await calendar.execute(input, readRules)
  assert.equal(customDay.schedule.kind, "makeup")
  assert.equal(customDay.publicHoliday.kind, "workday")
  await assert.rejects(
    () =>
      calendar.execute(
        { action: "day", payload: { date: "2026-02-30" } },
        readRules
      ),
    /有效的日历日期/
  )
} finally {
  globalThis.fetch = originalFetch
}

// 使用真实 Mastra、libSQL 和安装目录副本，仅把模型及原生桌面动作替换成本地夹具。
const root = await mkdtemp(join(tmpdir(), "application-assistant-test-"))
const events = []
const tools = []
const requests = []
const plans = []
const clients = new Set()
let child
let rpc
let stopChild
let toolError = ""
let waitForRequest
let failureMode = false
let repeatedFailure
const server = createServer(async (request, response) => {
  clients.add(response)
  response.on("close", () => clients.delete(response))
  let body = ""
  for await (const chunk of request) body += chunk
  const payload = JSON.parse(body)
  requests.push({
    path: request.url,
    token: request.headers.authorization,
    payload
  })
  const plan =
    plans.shift() ||
    repeatedFailure ||
    (failureMode ? { type: "http-error" } : undefined)
  waitForRequest?.()
  waitForRequest = null
  if (plan?.type === "hang") return
  if (plan?.type === "http-error") {
    if (plan.repeat) repeatedFailure = plan
    response.writeHead(plan.status || 429, {
      "content-type": "application/json"
    })
    response.end(
      JSON.stringify({
        error: {
          message: plan.message || "测试模型限流",
          type: plan.errorType || "rate_limit_error",
          code: plan.code || "rate_limit_exceeded",
          ...(plan.detail ? { detail: plan.detail } : {})
        }
      })
    )
    return
  }
  response.writeHead(200, { "content-type": "text/event-stream" })
  let sequence = 0
  const emit = (type, value) =>
    response.write(
      `${request.url === "/v1/messages" ? `event: ${type}\n` : ""}data: ${JSON.stringify({ type, sequence_number: sequence++, ...value })}\n\n`
    )
  const id = `resp_${randomUUID()}`
  if (request.url === "/v1/chat/completions") {
    const chunk = (delta, finish_reason = null) =>
      response.write(
        `data: ${JSON.stringify({
          id,
          object: "chat.completion.chunk",
          created: 1700000000,
          model: payload.model,
          choices: [{ index: 0, delta, finish_reason }]
        })}\n\n`
      )
    if (plan?.type === "tool") {
      chunk({
        role: "assistant",
        tool_calls: [
          {
            index: 0,
            id: "call_chat",
            type: "function",
            function: { name: plan.name, arguments: JSON.stringify(plan.args) }
          }
        ]
      })
      chunk({}, "tool_calls")
    } else {
      chunk({ role: "assistant", content: plan?.text ?? "Chat 回复" })
      chunk({}, "stop")
    }
    response.end("data: [DONE]\n\n")
    return
  }
  if (request.url === "/v1/messages") {
    emit("message_start", {
      message: {
        id,
        type: "message",
        role: "assistant",
        model: payload.model,
        content: [],
        stop_reason: null,
        stop_sequence: null,
        usage: { input_tokens: 12, output_tokens: 0 }
      }
    })
    if (plan?.type === "tool") {
      emit("content_block_start", {
        index: 0,
        content_block: {
          type: "tool_use",
          id: "call_anthropic",
          name: plan.name,
          input: {}
        }
      })
      emit("content_block_delta", {
        index: 0,
        delta: {
          type: "input_json_delta",
          partial_json: JSON.stringify(plan.args)
        }
      })
    } else {
      emit("content_block_start", {
        index: 0,
        content_block: { type: "text", text: "" }
      })
      emit("content_block_delta", {
        index: 0,
        delta: { type: "text_delta", text: plan?.text ?? "Claude 回复" }
      })
    }
    emit("content_block_stop", { index: 0 })
    emit("message_delta", {
      delta: {
        stop_reason: plan?.type === "tool" ? "tool_use" : "end_turn",
        stop_sequence: null
      },
      usage: { output_tokens: 8 }
    })
    emit("message_stop", {})
    response.end()
    return
  }
  emit("response.created", {
    response: {
      id,
      created_at: 1700000000,
      model: payload.model,
      status: "in_progress"
    }
  })
  if (plan?.type === "mixed") {
    const output = plan.calls.map(({ name, args }, index) => ({
      id: `fc_${index}`,
      type: "function_call",
      call_id: `call_${randomUUID()}`,
      name,
      arguments: JSON.stringify(args),
      status: "completed"
    }))
    for (const [index, item] of output.entries()) {
      emit("response.output_item.added", {
        output_index: index,
        item: { ...item, arguments: "" }
      })
      emit("response.function_call_arguments.delta", {
        output_index: index,
        item_id: item.id,
        delta: item.arguments
      })
      emit("response.function_call_arguments.done", {
        output_index: index,
        item_id: item.id,
        arguments: item.arguments
      })
      emit("response.output_item.done", { output_index: index, item })
    }
    emit("response.completed", {
      response: {
        id,
        created_at: 1700000000,
        model: payload.model,
        status: "completed",
        output,
        usage: { input_tokens: 12, output_tokens: 8, total_tokens: 20 }
      }
    })
    response.end("data: [DONE]\n\n")
    return
  }
  const reasoning = plan?.reasoning
    ? {
        id: "rs_fixture",
        type: "reasoning",
        summary: [{ type: "summary_text", text: "选择对应的桌宠工具。" }],
        encrypted_content: "encrypted-fixture-reasoning"
      }
    : null
  if (reasoning) {
    emit("response.output_item.added", {
      output_index: 0,
      item: { ...reasoning, summary: [] }
    })
    emit("response.reasoning_summary_text.delta", {
      item_id: reasoning.id,
      output_index: 0,
      summary_index: 0,
      delta: reasoning.summary[0].text
    })
    emit("response.output_item.done", { output_index: 0, item: reasoning })
  }
  const outputIndex = reasoning ? 1 : 0
  const item =
    plan?.type === "tool"
      ? {
          id: "fc_1",
          type: "function_call",
          call_id: `call_${randomUUID()}`,
          name: plan.name,
          arguments: JSON.stringify(plan.args),
          status: "completed"
        }
      : {
          id: "msg_1",
          type: "message",
          role: "assistant",
          status: "completed",
          content: [
            {
              type: "output_text",
              text: plan?.text ?? "模型回复",
              annotations: []
            }
          ]
        }
  emit("response.output_item.added", {
    output_index: outputIndex,
    item: {
      ...item,
      ...(plan?.type === "tool" ? { arguments: "" } : { content: [] })
    }
  })
  if (plan?.type === "tool") {
    emit("response.function_call_arguments.delta", {
      output_index: outputIndex,
      item_id: item.id,
      delta: item.arguments
    })
    emit("response.function_call_arguments.done", {
      output_index: outputIndex,
      item_id: item.id,
      arguments: item.arguments
    })
  } else {
    emit("response.content_part.added", {
      output_index: outputIndex,
      item_id: item.id,
      content_index: 0,
      part: { type: "output_text", text: "", annotations: [] }
    })
    emit("response.output_text.delta", {
      output_index: outputIndex,
      item_id: item.id,
      content_index: 0,
      delta: item.content[0].text
    })
  }
  emit("response.output_item.done", { output_index: outputIndex, item })
  emit("response.completed", {
    response: {
      id,
      created_at: 1700000000,
      model: payload.model,
      status: "completed",
      output: reasoning ? [reasoning, item] : [item],
      usage: { input_tokens: 12, output_tokens: 8, total_tokens: 20 }
    }
  })
  response.end()
})
await new Promise((resolve) => server.listen(0, "127.0.0.1", resolve))
const baseURL = `http://127.0.0.1:${server.address().port}/v1`
const runtimePath = join(root, "installed", "assistant")
const storageDir = join(root, "storage")

async function startChild(profile = "desktop") {
  const pending = new Map()
  let stderr = ""
  child = spawn(process.execPath, [join(runtimePath, "agent.mjs")], {
    cwd: root,
    env: { ...process.env, NODE_PATH: "" },
    stdio: ["pipe", "pipe", "pipe"]
  })
  child.stderr.on("data", (bytes) => {
    stderr = (stderr + bytes.toString()).slice(-12000)
  })
  createInterface({ input: child.stdout }).on("line", (line) => {
    const message = JSON.parse(line)
    if (message.type === "event") events.push(message.event)
    if (message.type === "tool") {
      tools.push(message)
      child.stdin.write(
        JSON.stringify({
          type: "tool-result",
          id: message.id,
          ...(toolError
            ? { error: toolError }
            : {
                result: {
                  action: message.args.action,
                  message: "原生动作已执行",
                  ...(["inspect_page", "read_page"].includes(message.name)
                    ? {
                        tabId: "fixture-tab",
                        html: "<main>测试网页</main>",
                        text: "测试网页"
                      }
                    : {}),
                  ...(message.name === "read_app_ui" ||
                  message.name === "interact_app_ui"
                    ? {
                        windowLabel: "tool-window-image-workbench",
                        snapshotId:
                          message.name === "read_app_ui"
                            ? "before-fill"
                            : "after-fill",
                        nodes: [
                          {
                            nodeId: "1",
                            name: "图片提示词",
                            value: message.args.text || ""
                          }
                        ],
                        ...(message.name === "interact_app_ui"
                          ? { actionDispatched: true }
                          : {})
                      }
                    : {})
                }
              })
        }) + "\n"
      )
    } else if (message.id) {
      const waiter = pending.get(message.id)
      pending.delete(message.id)
      if (message.error) waiter?.reject(new Error(message.error))
      else waiter?.resolve(message.result)
    }
  })
  child.on("exit", (code) => {
    for (const waiter of pending.values())
      waiter.reject(new Error(`助手进程退出 ${code}: ${stderr}`))
    pending.clear()
  })
  rpc = (method, params = {}) => {
    const id = randomUUID()
    const result = new Promise((resolve, reject) =>
      pending.set(id, { resolve, reject })
    )
    child.stdin.write(JSON.stringify({ id, method, params }) + "\n")
    return result
  }
  stopChild = async () => {
    const exited = once(child, "exit")
    child.stdin.end()
    await exited
  }
  const initialized = await rpc("initialize", {
    storageDir:
      profile === "browser" ? join(root, "browser-storage") : storageDir,
    profile
  })
  assert.equal(initialized.ready, true)
}
function turn(threadId, message) {
  return {
    runId: randomUUID(),
    threadId,
    message,
    targetId: "test-provider",
    providerName: "测试 Provider",
    model: "agent-test",
    token: "loopback-only",
    baseURL
  }
}
const watchdog = setTimeout(() => {
  console.error("助手测试超过 60 秒")
  child?.kill()
  for (const client of clients) client.destroy()
  server.closeAllConnections()
}, 60000)
try {
  await cp(resolve("src-tauri/node/assistant"), runtimePath, {
    recursive: true
  })
  await startChild()
  const thread = await rpc("create-thread")
  assert.ok(thread.id)
  const params = turn(thread.id, "让桌宠读书")
  params.selectedSkills = [
    {
      id: "weekly",
      name: "软件周报",
      source: "software",
      content: "先梳理软件周报。"
    },
    {
      id: "format",
      name: "助手格式",
      source: "assistant",
      instructions: "再应用助手的输出格式。"
    }
  ]
  plans.push(
    {
      type: "tool",
      name: "set_pet_action",
      reasoning: true,
      args: { action: "read_book", message: "正在读书" }
    },
    { text: "已让桌宠开始读书。" }
  )
  const result = await rpc("run", params)
  assert.equal(result.text, "已让桌宠开始读书。")
  assert.equal(tools.length, 1)
  assert.equal(tools[0].args.action, "read_book")
  // 连续工具轮数超过原来的 8/12 轮后，仍须继续到最终回答。
  const longThread = await rpc("create-thread")
  const beforeLongTools = tools.length
  plans.push(
    ...Array.from({ length: 16 }, () => ({
      type: "tool",
      name: "set_pet_action",
      args: { action: "read_book" }
    })),
    { text: "长任务全部完成。" }
  )
  const longResult = await rpc(
    "run",
    turn(longThread.id, "连续执行长任务并返回最终结果")
  )
  assert.equal(longResult.text, "长任务全部完成。")
  assert.equal(tools.length - beforeLongTools, 16)
  await rpc("delete-thread", { threadId: longThread.id })
  assert.ok(
    events.some(
      (event) => event.type === "text-delta" && event.text.includes("读书")
    )
  )
  assert.ok(
    events.some(
      (event) => event.type === "tool-start" && event.name === "set_pet_action"
    )
  )
  assert.ok(
    events.some(
      (event) =>
        event.type === "tool-end" && event.output.message === "原生动作已执行"
    )
  )
  assert.equal(requests[0].path, "/v1/responses")
  assert.equal(requests[0].token, "Bearer loopback-only")
  assert.equal(requests[0].payload.model, "agent-test")
  // 桌面助手的代理关闭上游存储，工具续答必须自带调用正文和结果。
  const desktopContinuation = requests[1].payload.input
  const desktopToolCall = desktopContinuation.find(
    (item) => item.type === "function_call" && item.name === "set_pet_action"
  )
  assert.ok(desktopToolCall, "关闭上游存储后不能仅发送工具调用的引用")
  assert.ok(
    desktopContinuation.some(
      (item) =>
        item.type === "function_call_output" &&
        item.call_id === desktopToolCall.call_id
    )
  )
  assert.equal(requests[1].payload.store, false)
  assert.equal(requests[1].payload.previous_response_id, undefined)
  assert.ok(desktopContinuation.every((item) => item.type !== "item_reference"))
  assert.ok(
    desktopContinuation.some(
      (item) =>
        item.type === "reasoning" &&
        item.encrypted_content === "encrypted-fixture-reasoning"
    ),
    "续答必须携带上游返回的加密推理内容"
  )
  assert.equal(
    requests[0].payload.max_output_tokens,
    8192,
    "模型请求携带输出预算"
  )
  assert.equal(
    requests[0].payload.tools.length,
    catalog.length + Object.keys(modules).length - 6
  )
  assert.ok(
    !requests[0].payload.tools.some(
      (tool) => tool.name === "assistant_workspace_files"
    )
  )
  const requestText = JSON.stringify(requests[0].payload)
  const firstSkill = requestText.indexOf(params.selectedSkills[0].content)
  const secondSkill = requestText.indexOf(params.selectedSkills[1].instructions)
  assert.ok(firstSkill >= 0 && secondSkill > firstSkill)
  for (const tool of Object.values(modules))
    assert.ok(
      requests[0].payload.tools.some((item) => item.name === tool.id),
      tool.id
    )
  assert.ok(
    requests[0].payload.tools.some((tool) => tool.name === "call_app_api")
  )
  assert.ok(
    JSON.stringify(requests[0].payload).includes(
      "应用业务操作使用 app_ 模块工具直接在后台完成"
    )
  )
  assert.ok(
    !requests[0].payload.tools.some((tool) => tool.name === "read_app_ui")
  )
  assert.ok(
    !requests[0].payload.tools.some((tool) => tool.name === "interact_app_ui")
  )
  assert.ok(
    JSON.stringify(requests[1].payload.input).includes("原生动作已执行"),
    "原生结果回到下一轮模型上下文"
  )
  let history = await rpc("messages", { threadId: thread.id })
  assert.ok(JSON.stringify(history.messages).includes("已让桌宠开始读书。"))
  assert.equal(history.messages[0].role, "user", "每页按对话顺序返回")
  const savedTool = history.messages
    .flatMap((message) => message.content.parts || [])
    .find((part) => part.toolInvocation?.toolName === "set_pet_action")
  assert.equal(savedTool?.toolInvocation.args.action, "read_book")
  assert.equal(savedTool?.toolInvocation.result.message, "原生动作已执行")
  assert.equal(
    history.messages[0].id,
    params.runId,
    "消息 ID 用于恢复窗口时识别当前轮次"
  )
  console.log(
    "真实历史消息结构：",
    JSON.stringify(
      history.messages.map((message) => ({
        role: message.role,
        partTypes: message.content.parts?.map((part) => part.type)
      }))
    )
  )
  plans.push({ text: "记得，你让桌宠读书。" })
  // 切换记录要能在流式回复期间展示，并随原始消息恢复。
  const switchedTurn = {
    ...turn(thread.id, "我刚才让你做了什么？"),
    model: "next-agent-test",
    targetId: "next-provider",
    providerName: "第二个服务商"
  }
  const modelSwitch = {
    from: {
      model: params.model,
      targetId: params.targetId,
      providerName: params.providerName
    },
    to: {
      model: switchedTurn.model,
      targetId: switchedTurn.targetId,
      providerName: switchedTurn.providerName
    }
  }
  await rpc("run", switchedTurn)
  assert.ok(
    JSON.stringify(requests.at(-1).payload.input).includes("让桌宠读书"),
    "多轮会话自动加载记忆"
  )
  assert.ok(
    JSON.stringify(requests.at(-1).payload.input).includes(
      "已让桌宠开始读书。"
    ),
    "切换服务商后直接携带上一轮回复正文"
  )
  assert.ok(
    requests
      .at(-1)
      .payload.input.every((item) => item.type !== "item_reference"),
    "切换服务商不能引用其他上游保存的消息 ID"
  )
  assert.deepEqual(
    events.filter((event) => event.type === "model-switch"),
    [
      {
        type: "model-switch",
        modelSwitch,
        runId: switchedTurn.runId,
        threadId: thread.id
      }
    ]
  )
  plans.push({ text: "继续原会话。" })
  await rpc("run", {
    ...turn(thread.id, "继续用这个模型"),
    model: switchedTurn.model,
    targetId: switchedTurn.targetId,
    providerName: switchedTurn.providerName
  })
  assert.equal(
    events.filter((event) => event.type === "model-switch").length,
    1
  )
  assert.ok(
    !JSON.stringify(requests.at(-1).payload.input).includes("modelSwitch"),
    "展示记录不能进入模型上下文"
  )

  const other = await rpc("create-thread")
  plans.push({ text: "这是新会话。" })
  await rpc("run", turn(other.id, "新的话题"))
  assert.ok(
    !JSON.stringify(requests.at(-1).payload.input).includes("让桌宠读书"),
    "会话之间隔离"
  )
  await stopChild()
  await startChild()
  history = await rpc("messages", { threadId: thread.id })
  assert.ok(
    JSON.stringify(history.messages).includes("记得，你让桌宠读书。"),
    "后台重启后本地记忆仍在"
  )
  assert.deepEqual(
    history.messages
      .filter((message) => message.content.metadata?.modelSwitch)
      .map((message) => [message.id, message.content.metadata.modelSwitch]),
    [[switchedTurn.runId, modelSwitch]]
  )
  assert.equal(
    events.filter((event) => event.type === "model-switch").length,
    1
  )
  assert.equal((await rpc("threads")).total, 2)
  // 工作区归属随会话持久化，最新记录查询独立于总历史分页。
  const workspaceThread = await rpc("create-thread", {
    workspaceId: "project-a",
    message: "核对工作区会话"
  })
  assert.equal(workspaceThread.title, "核对工作区会话")
  assert.equal(workspaceThread.metadata.workspaceId, "project-a")
  const projectHistory = await rpc("threads", { workspaceId: "project-a" })
  assert.deepEqual(
    projectHistory.threads.map((item) => item.id),
    [workspaceThread.id]
  )
  const generalHistory = await rpc("threads", { workspaceId: null })
  assert.equal(generalHistory.threads.length, 1)
  assert.notEqual(generalHistory.threads[0].id, workspaceThread.id)
  assert.equal(
    (await rpc("threads", { workspaceId: "project-b" })).threads.length,
    0
  )
  await rpc("delete-thread", { threadId: workspaceThread.id })

  // 静默任务直接回调业务接口，不应派发任何窗口或控件操作。
  const apiThread = await rpc("create-thread")
  const apiStart = tools.length
  plans.push(
    { type: "tool", name: "read_app_api", args: { module: "images" } },
    {
      type: "tool",
      name: "call_app_api",
      args: { channel: "tools:image-history", payload: {} }
    },
    { text: "已在后台查询图片任务。" }
  )
  assert.equal(
    (await rpc("run", turn(apiThread.id, "静默查询图片任务"))).text,
    "已在后台查询图片任务。"
  )
  assert.deepEqual(
    tools.slice(apiStart).map((item) => item.name),
    ["read_app_api", "call_app_api"]
  )
  assert.deepEqual(tools.at(-1).args, {
    channel: "tools:image-history",
    payload: {}
  })
  await rpc("delete-thread", { threadId: apiThread.id })

  const uiThread = await rpc("create-thread")
  const uiParams = {
    ...turn(uiThread.id, "读取图片工作台的界面并在输入框中填写一张游乐园照片"),
    surface: "desktop"
  }
  const fillArgs = {
    windowLabel: "tool-window-image-workbench",
    snapshotId: "before-fill",
    nodeId: "1",
    action: "fill",
    text: "一张游乐园照片"
  }
  plans.push(
    {
      type: "tool",
      name: "read_app_ui",
      args: { windowLabel: fillArgs.windowLabel }
    },
    { type: "tool", name: "interact_app_ui", args: fillArgs },
    { text: "提示词已填写，等待生成。" }
  )
  assert.equal((await rpc("run", uiParams)).text, "提示词已填写，等待生成。")
  assert.deepEqual(tools.at(-1).args, fillArgs)
  assert.equal(tools.at(-1).runId, uiParams.runId)
  assert.equal(tools.at(-1).surface, "desktop")
  assert.ok(
    JSON.stringify(requests.at(-1).payload.input).includes("after-fill")
  )
  await rpc("delete-thread", { threadId: uiThread.id })

  const cancelParams = turn(thread.id, "等待取消")
  const requested = new Promise((resolve) => {
    waitForRequest = resolve
  })
  plans.push({ type: "hang" })
  const running = rpc("run", cancelParams)
  await requested
  await assert.rejects(rpc("run", turn(other.id, "不应并发")), /已有任务/)
  await rpc("cancel", { runId: cancelParams.runId })
  assert.equal((await running).cancelled, true)
  const earlyCancel = turn(other.id, "启动前取消")
  await rpc("cancel", { runId: earlyCancel.runId })
  assert.equal((await rpc("run", earlyCancel)).cancelled, true)

  // 模型先发出可选项，用户选定后直接调用日历工具并保留前文。
  const calendarThread = await rpc("create-thread")
  const clarification = {
    question: "单双号指周六当天日期，还是每隔一周轮换？",
    options: ["按周六当天日期的单双号排班", "按隔周轮换设置大小周"]
  }
  const beforeChoice = { tools: tools.length, requests: requests.length }
  plans.push({
    type: "mixed",
    calls: [
      {
        name: "app_calendar",
        args: {
          action: "calendar-rule-delete",
          payload: { id: "不应执行", revision: 1 }
        }
      },
      { name: "ask_user_choice", args: clarification }
    ]
  })
  const choice = await rpc(
    "run",
    turn(calendarThread.id, "单号周六休息，双号周六上班，周日固定休息")
  )
  assert.equal(choice.text, clarification.question)
  assert.equal(tools.length, beforeChoice.tools)
  assert.equal(requests.length, beforeChoice.requests + 1)
  assert.ok(
    events.some(
      (event) =>
        event.type === "tool-end" &&
        event.name === "ask_user_choice" &&
        event.output.options[0] === clarification.options[0]
    )
  )
  const choiceHistory = await rpc("messages", { threadId: calendarThread.id })
  assert.ok(
    choiceHistory.messages.some((message) =>
      message.content.parts?.some(
        (part) =>
          part.toolInvocation?.result?.question === clarification.question
      )
    )
  )
  const calendarStart = tools.length
  plans.push(
    {
      type: "tool",
      name: "app_calendar",
      args: { action: "calendar-rule-list", payload: {} }
    },
    {
      type: "tool",
      name: "app_calendar",
      args: {
        action: "calendar-rule-batch",
        payload: {
          operations: [
            {
              operation: "save",
              rule: {
                title: "双号周六上班",
                kind: "work",
                repeat: "weekly",
                weekdays: [5],
                dateParity: "even",
                priority: 20
              }
            }
          ]
        }
      }
    },
    {
      type: "tool",
      name: "app_calendar",
      args: { action: "calendar-rule-list", payload: {} }
    },
    { text: "已按周六当天日期设置单双号排班，周日休息。" }
  )
  const calendarResult = await rpc(
    "run",
    turn(calendarThread.id, clarification.options[0])
  )
  assert.match(calendarResult.text, /当天日期/)
  assert.deepEqual(
    tools.slice(calendarStart).map((tool) => [tool.name, tool.args.action]),
    [
      ["app_calendar", "calendar-rule-list"],
      ["app_calendar", "calendar-rule-batch"],
      ["app_calendar", "calendar-rule-list"]
    ]
  )
  assert.equal(tools.at(-2).args.payload.operations[0].rule.dateParity, "even")
  assert.ok(
    JSON.stringify(requests.at(-1).payload).includes("用户已澄清为日期单双号")
  )
  assert.ok(
    JSON.stringify(requests.at(-1).payload.input).includes("单号周六休息")
  )
  assert.ok(
    JSON.stringify(requests.at(-1).payload.input).includes(
      clarification.options[0]
    )
  )
  // 多天请假保留日期和首末时刻，沿用排班的读取、批量写入和回读链路。
  const leaveStart = tools.length
  const leaveRule = {
    title: "请假",
    kind: "leave",
    repeat: "once",
    startDate: "2026-11-25",
    endDate: "2026-11-27",
    startTime: "14:00",
    endTime: "10:00"
  }
  plans.push(
    { type: "tool", name: "read_app_api", args: { module: "calendar" } },
    {
      type: "tool",
      name: "call_app_api",
      args: { channel: "quick-notes:calendar-rule-list" }
    },
    {
      type: "tool",
      name: "call_app_api",
      args: {
        channel: "quick-notes:calendar-rule-batch",
        payload: { operations: [{ operation: "save", rule: leaveRule }] }
      }
    },
    {
      type: "tool",
      name: "call_app_api",
      args: { channel: "quick-notes:calendar-rule-list" }
    },
    { text: "已记录 11 月 25 日 14:00 到 11 月 27 日 10:00 的请假。" }
  )
  await rpc(
    "run",
    turn(
      calendarThread.id,
      "在便签日历记下 2026 年 11 月 25 日 14:00 到 27 日 10:00 的请假"
    )
  )
  assert.deepEqual(
    tools
      .slice(leaveStart)
      .map((tool) => tool.args.channel || tool.args.module),
    [
      "calendar",
      "quick-notes:calendar-rule-list",
      "quick-notes:calendar-rule-batch",
      "quick-notes:calendar-rule-list"
    ]
  )
  assert.deepEqual(tools.at(-2).args.payload.operations[0].rule, leaveRule)
  const leaveRequest = JSON.stringify(requests.at(-1).payload)
  assert.match(leaveRequest, /本地日期为 \d{4}-\d{2}-\d{2}/)
  assert.match(leaveRequest, /连续多天使用一条规则/)
  await rpc("delete-thread", { threadId: calendarThread.id })

  for (const api of ["responses", "chat", "messages"]) {
    const emptyThread = await rpc("create-thread")
    const beforeEmpty = requests.length
    plans.push({ text: "   " })
    await assert.rejects(
      rpc("run", { ...turn(emptyThread.id, "周六当天日期单双号"), api }),
      /模型返回了空回复/
    )
    assert.equal(
      requests.length - beforeEmpty,
      1,
      "空回复不自动重复请求或执行操作"
    )
    await rpc("delete-thread", { threadId: emptyThread.id })
  }

  failureMode = true
  const beforeRateLimit = requests.length
  await assert.rejects(rpc("run", turn(thread.id, "测试限流")), (error) => {
    assert.match(error.message, /模型请求失败/)
    assert.match(error.message, /限流|429/)
    return true
  })
  assert.equal(requests.length - beforeRateLimit, 1, "限流后不自动重试")
  failureMode = false
  toolError = "桌宠尚未启用"
  plans.push(
    { type: "tool", name: "set_pet_action", args: { action: "sleep" } },
    { text: "桌宠尚未启用，动作未执行。" }
  )
  const failedTool = await rpc("run", turn(other.id, "让桌宠睡觉"))
  assert.match(failedTool.text, /未执行/)
  assert.ok(
    events.some(
      (event) =>
        event.type === "tool-error" && String(event.error).includes("未启用")
    ),
    "原生工具错误要报告失败"
  )
  toolError = ""
  plans.splice(0)
  const upstreamFailureThread = await rpc("create-thread")
  const beforeUpstreamRequests = requests.length
  const beforeUpstreamTools = tools.length
  plans.push(
    {
      type: "tool",
      name: "set_pet_action",
      args: { action: "jump" }
    },
    {
      type: "http-error",
      status: 502,
      message: "Upstream request failed（HTTP 502）：工具结果无法继续处理",
      errorType: "upstream_error",
      code: "upstream_unavailable",
      repeat: true
    }
  )
  await assert.rejects(
    rpc("run", turn(upstreamFailureThread.id, "让桌宠跳跃后继续回答")),
    (error) => {
      assert.match(error.message, /模型续答失败（本轮已有 1 次工具调用完成）/)
      assert.match(error.message, /工具结果无法继续处理/)
      assert.equal((error.message.match(/HTTP 502/g) || []).length, 1)
      return true
    },
    "工具循环后的模型错误要保留上游原因和状态码"
  )
  assert.equal(
    requests.length - beforeUpstreamRequests,
    2,
    "模型失败后不自动重试"
  )
  assert.equal(
    tools.length - beforeUpstreamTools,
    1,
    "模型续答失败不能重复执行已完成的工具"
  )
  assert.equal(
    requests.some((request) =>
      JSON.stringify(request.payload).includes("HTTP 502）（HTTP 502")
    ),
    false,
    "错误消息不能重复追加 HTTP 状态码"
  )
  failureMode = false
  repeatedFailure = undefined
  plans.push({
    type: "http-error",
    status: 502,
    message: "上游返回 HTTP 502（Bad Gateway）",
    errorType: "upstream_error"
  })
  const failureTurn = {
    ...turn(upstreamFailureThread.id, "继续未完成的任务"),
    targetId: "backup-provider",
    providerName: "备用 Provider"
  }
  await assert.rejects(rpc("run", failureTurn), /模型请求失败.*HTTP 502/)
  const failureHistory = await rpc("messages", {
    threadId: upstreamFailureThread.id
  })
  assert.deepEqual(
    failureHistory.messages.find((message) => message.id === failureTurn.runId)
      .content.metadata.modelSwitch,
    {
      from: {
        model: failureTurn.model,
        targetId: "test-provider",
        providerName: "测试 Provider"
      },
      to: {
        model: failureTurn.model,
        targetId: failureTurn.targetId,
        providerName: failureTurn.providerName
      }
    },
    "同名模型切换来源后，即使请求失败也保留记录"
  )
  assert.ok(
    failureHistory.messages.some(
      (message) =>
        message.role === "assistant" &&
        message.error?.includes("HTTP 502") &&
        message.content.parts.every((part) => part.type !== "text")
    ),
    "首个模型请求失败后，历史中的空白回复应带上错误信息"
  )
  await rpc("delete-thread", { threadId: upstreamFailureThread.id })
  for (const api of ["chat", "messages"]) {
    const thread = await rpc("create-thread")
    plans.push(
      { type: "tool", name: "set_pet_action", args: { action: "jump" } },
      { text: `${api} 工具调用成功` }
    )
    const result = await rpc("run", { ...turn(thread.id, "让桌宠跳跃"), api })
    assert.equal(result.text, `${api} 工具调用成功`)
    assert.equal(
      requests.at(-1).path,
      api === "chat" ? "/v1/chat/completions" : "/v1/messages"
    )
    assert.ok(
      JSON.stringify(requests.at(-1).payload.messages).includes(
        "原生动作已执行"
      )
    )
    await rpc("delete-thread", { threadId: thread.id })
  }
  // 公共记忆独立于会话，跨窗口编辑冲突、停用注入和重启恢复都走真实 libSQL。
  await rpc("save-public-memory", {
    text: "用户希望使用简体中文，项目名称是小猴助手。",
    previous: ""
  })
  await assert.rejects(
    rpc("save-public-memory", { text: "过期编辑", previous: "" }),
    /其他窗口更新/
  )
  plans.push({ text: "我记得项目名。" })
  await rpc("run", turn(other.id, "我有什么偏好？"))
  assert.match(JSON.stringify(requests.at(-1).payload), /小猴助手/)
  plans.push({ text: "公共记忆已关闭。" })
  await rpc("run", {
    ...turn(other.id, "新消息"),
    settings: { sharedMemoryEnabled: false }
  })
  assert.ok(
    !JSON.stringify(requests.at(-1).payload).includes("项目名称是小猴助手"),
    "关闭后不注入公共记忆"
  )
  plans.push(
    {
      type: "tool",
      name: "update_public_memory",
      args: { content: "用户喜欢简洁回答，项目名称是小猴助手。" }
    },
    { text: "已记住。" }
  )
  await rpc("run", turn(thread.id, "请记住我喜欢简洁回答"))
  assert.match((await rpc("public-memory")).text, /简洁回答/)
  assert.ok(
    !tools.some((tool) => tool.name === "update_public_memory"),
    "记忆工具在 Mastra 内执行，不经过原生动作桥"
  )
  const originalHistory = await rpc("messages", { threadId: thread.id })
  const observation =
    "<observations>\n- 用户让桌宠读书，随后要求简洁回答；项目名称是小猴助手。保留执行成功记录。\n</observations>\n<current-task>\n等待下一条用户消息。\n</current-task>"
  plans.push({ text: observation })
  const compressed = await rpc("compress", {
    ...turn(thread.id, ""),
    settings: { contextWindow: 32000 }
  })
  assert.equal(compressed.compressed, true)
  let context = await rpc("context", { threadId: thread.id })
  assert.match(context.summary, /桌宠读书/)
  assert.ok(context.lastObservedAt)
  const compressedHistory = await rpc("messages", { threadId: thread.id })
  assert.deepEqual(
    compressedHistory.messages
      .filter((message) => message.role === "user")
      .map((message) => message.id),
    originalHistory.messages
      .filter((message) => message.role === "user")
      .map((message) => message.id),
    "压缩保留原始消息"
  )
  plans.push({ text: "摘要承接了之前的要求。" })
  await rpc("run", turn(thread.id, "继续"))
  assert.match(JSON.stringify(requests.at(-1).payload), /桌宠读书/)
  assert.ok(
    !JSON.stringify(requests.at(-1).payload).includes("测试限流"),
    "已压缩的原始消息不再反复发送"
  )
  const savedSummary = (await rpc("context", { threadId: thread.id })).summary
  failureMode = true
  await assert.rejects(rpc("compress", turn(thread.id, "")), /限流|429/)
  failureMode = false
  assert.equal(
    (await rpc("context", { threadId: thread.id })).summary,
    savedSummary,
    "摘要生成失败不覆盖成功检查点"
  )
  await stopChild()
  await startChild()
  context = await rpc("context", { threadId: thread.id })
  assert.equal(context.summary, savedSummary, "重启恢复摘要和游标")
  assert.match((await rpc("public-memory")).text, /简洁回答/)
  plans.push({ text: "重启后继续原会话。" })
  await rpc("run", turn(thread.id, "重启后继续"))
  assert.match(JSON.stringify(requests.at(-1).payload), /桌宠读书/)
  const autoThread = await rpc("create-thread")
  plans.push({ text: "保留长消息。" })
  await rpc("run", {
    ...turn(autoThread.id, "原始长消息：" + "配置项目约束".repeat(1700)),
    settings: { autoCompress: false }
  })
  const beforeAuto = requests.length
  plans.push(
    {
      text: "<observations>\n- 用户提供了长配置，必须保留项目约束。\n</observations>"
    },
    { text: "已按配置继续。" }
  )
  await rpc("run", {
    ...turn(autoThread.id, "继续长任务"),
    settings: { contextWindow: 8192, compressionThreshold: 30 }
  })
  assert.ok(
    requests.length >= beforeAuto + 2,
    "达到阈值后自动调用摘要模型，再继续回答"
  )
  assert.match(
    (await rpc("context", { threadId: autoThread.id })).summary,
    /项目约束/
  )
  // 图片以三种协议的原生多模态结构发送，并由历史恢复，不退化为文字占位。
  const visionThread = await rpc("create-thread")
  const png =
    "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAusB9Y9ZlS4AAAAASUVORK5CYII="
  for (const api of ["responses", "chat", "messages"]) {
    plans.push({ text: "已查看图片" })
    await rpc("run", {
      ...turn(visionThread.id, "查看图片"),
      api,
      images: [{ dataUrl: png, mimeType: "image/png" }],
      settings: {
        autoCompress: false,
        disabledTools: [
          "set_pet_action",
          "update_public_memory",
          "read_app_ui",
          "interact_app_ui"
        ],
        skills: [
          {
            id: "own",
            name: "助手专属技能",
            description: "测试目录",
            instructions: "不应自动发送整份技能正文",
            enabled: true
          },
          { id: "off", name: "已停用技能", enabled: false }
        ]
      }
    })
    const body = JSON.stringify(requests.at(-1).payload)
    assert.ok(body.includes("iVBORw0KGgo"), api + " 必须发送图片数据")
    assert.ok(body.includes("助手专属技能"))
    assert.ok(
      !body.includes("不应自动发送整份技能正文"),
      "技能正文应按需通过工具读取"
    )
    const registered = requests
      .at(-1)
      .payload.tools.map((tool) => tool.name || tool.function?.name)
    assert.ok(
      !registered.includes("set_pet_action"),
      "停用工具不进入模型工具清单"
    )
    assert.ok(!registered.includes("update_public_memory"))
    assert.ok(!registered.includes("read_app_ui"))
    assert.ok(!registered.includes("interact_app_ui"))
    assert.ok(registered.includes("read_software_skills"))
    assert.ok(registered.includes("read_assistant_skills"))
  }
  const imageHistory = await rpc("messages", { threadId: visionThread.id })
  assert.equal(
    imageHistory.messages.filter(
      (message) =>
        message.role === "user" &&
        message.content.parts.some(
          (part) =>
            part.type === "file" &&
            part.mimeType === "image/png" &&
            part.data === png
        )
    ).length,
    3,
    "三种协议均以 Mastra 的 file part 恢复图片历史"
  )
  await rpc("delete-thread", { threadId: visionThread.id })

  await rpc("delete-thread", { threadId: autoThread.id })
  await rpc("delete-thread", { threadId: other.id })
  assert.equal((await rpc("threads")).total, 1)
  const firstScopedRequest = requests.length
  plans.push(
    {
      type: "tool",
      name: "assistant_workspace_files",
      args: { operation: "git-pull" }
    },
    { text: "当前工作区已完成拉取。" }
  )
  const scoped = await rpc("run", {
    ...turn(thread.id, "git pull 最新内容"),
    workspaceMode: true,
    workspaceAvailable: true,
    workspaceName: "Antigravity-Manager"
  })
  assert.equal(scoped.text, "当前工作区已完成拉取。")
  assert.equal(tools.at(-1).name, "assistant_workspace_files")
  assert.equal(tools.at(-1).args.operation, "git-pull")
  const scopedPayload = requests[firstScopedRequest].payload
  assert.ok(
    scopedPayload.tools.every(
      ({ name }) => name !== "app_git" && name !== "app_repos"
    )
  )
  assert.ok(JSON.stringify(scopedPayload).includes("Antigravity-Manager"))
  plans.push({ text: "端口在 `README.md:8` 中说明。" })
  const projectReply = await rpc("run", {
    ...turn(thread.id, "这个项目默认监听哪个端口？"),
    workspaceMode: true,
    workspaceAvailable: true,
    workspaceName: "当前项目",
    workspaceEvidence: [
      { path: "README.md", startLine: 8, text: "默认监听 3000 端口" }
    ]
  })
  assert.equal(projectReply.text, "端口在 `README.md:8` 中说明。")
  const projectPrompt = JSON.stringify(requests.at(-1).payload)
  assert.ok(projectPrompt.includes("以当前工作区的检索片段和文件为依据"))
  assert.ok(projectPrompt.includes("默认监听 3000 端口"))
  assert.ok(
    projectPrompt.includes(
      "历史对话和公共记忆里的项目资料不能作为当前工作区的事实"
    )
  )
  // 文件问答与改写共用模型配置，核对上下文传递及聊天历史隔离。
  const beforeSelection = await rpc("messages", { threadId: thread.id })
  for (const api of ["responses", "messages", "chat"]) {
    plans.push({ text: "简洁的段落。" })
    const result = await rpc("rewrite", {
      ...turn(thread.id, ""),
      api,
      text: "这是修改前的内容。",
      instruction: "简短一些",
      format: "markdown"
    })
    assert.equal(result.text, "简洁的段落。")
    const { payload } = requests.at(-1)
    assert.ok(!payload.tools?.length)
    assert.ok(JSON.stringify(payload).includes("这是修改前的内容。"))
    plans.push({ text: "**第 8 行**使用了前文中的端口。" })
    const answer = await rpc("ask", {
      ...turn(thread.id, ""),
      api,
      text: "应用监听此端口。",
      before: "端口设置为 3000。",
      after: "浏览器打开本地页面。",
      startLine: 8,
      endLine: 8,
      instruction: "这行用的是什么端口？",
      format: "markdown"
    })
    assert.equal(answer.text, "**第 8 行**使用了前文中的端口。")
    const askPayload = requests.at(-1).payload
    assert.ok(!askPayload.tools?.length)
    const prompt = JSON.stringify(askPayload)
    for (const part of [
      "端口设置为 3000。",
      "应用监听此端口。",
      "浏览器打开本地页面。",
      "这行用的是什么端口？"
    ]) {
      assert.ok(prompt.includes(part))
    }
  }
  assert.deepEqual(
    await rpc("messages", { threadId: thread.id }),
    beforeSelection
  )
  // SIMO 使用独立历史，同样支持长工具任务并持久化实际发送时的模型切换。
  await stopChild()
  await startChild("browser")
  const browserScope = { hostname: "example.test", profileId: "Default" }
  const browserThread = await rpc("create-thread", browserScope)
  const beforeBrowserTools = tools.length
  const beforeBrowserRequests = requests.length
  plans.push(
    ...Array.from({ length: 56 }, () => ({
      type: "tool",
      name: "inspect_page",
      args: {}
    })),
    { type: "tool", name: "inspect_page", args: { fresh: true } },
    { text: "网页长任务全部完成。" }
  )
  const browserTurn = {
    ...turn(browserThread.id, "检查网页并完成长任务"),
    ...browserScope,
    surface: "browser",
    sentAt: Date.now()
  }
  const browserResult = await rpc("run", browserTurn)
  assert.equal(browserResult.text, "网页长任务全部完成。")
  assert.equal(
    browserResult.replyTiming.at - browserTurn.sentAt,
    browserResult.replyTiming.durationMs
  )
  const timedBrowserHistory = await rpc("messages", {
    ...browserScope,
    threadId: browserThread.id
  })
  assert.equal(
    timedBrowserHistory.messages.find(({ role }) => role === "user")?.content
      .metadata.sentAt,
    browserTurn.sentAt
  )
  assert.deepEqual(
    timedBrowserHistory.messages.find(({ role }) => role === "assistant")
      ?.content.metadata.replyTiming,
    browserResult.replyTiming
  )
  assert.equal(tools.length - beforeBrowserTools, 57)
  assert.ok(
    tools.slice(beforeBrowserTools).every((tool) => !("fresh" in tool.args))
  )
  // 上游不保存响应，续答必须携带完整函数调用及其结果。
  const browserRequests = requests.slice(beforeBrowserRequests)
  assert.ok(browserRequests.length > 1)
  for (const { payload } of browserRequests) {
    assert.equal(payload.store, false)
    assert.equal(payload.previous_response_id, undefined)
    assert.ok(payload.input.every((item) => item.type !== "item_reference"))
  }
  const continuation = browserRequests[1].payload.input
  const toolOutput = continuation.find(
    (item) => item.type === "function_call_output"
  )
  assert.ok(toolOutput, "续答必须包含工具结果")
  assert.ok(
    continuation.some(
      (item) =>
        item.type === "function_call" && item.call_id === toolOutput.call_id
    ),
    "续答必须包含工具结果对应的原始调用"
  )
  assert.ok(
    requests
      .at(-1)
      .payload.tools.some(({ name }) => name === "execute_page_script")
  )
  const pageObservations = events.filter(
    (event) => event.runId === browserTurn.runId && event.type === "tool-end"
  )
  assert.equal(pageObservations[0].output.html, "<main>测试网页</main>")
  assert.equal(pageObservations[1].output.observation, "unchanged")
  assert.equal(pageObservations[1].output.html, undefined)
  assert.equal(pageObservations[1].output.text, undefined)
  assert.equal(pageObservations.at(-1).output.html, "<main>测试网页</main>")
  plans.push({ text: "新来源已完成回答。" })
  const switchedBrowserTurn = {
    ...browserTurn,
    runId: randomUUID(),
    message: "换来源继续",
    targetId: "backup-provider",
    providerName: "备用 Provider"
  }
  await rpc("run", switchedBrowserTurn)
  assert.ok(
    events.some(
      (event) =>
        event.runId === switchedBrowserTurn.runId &&
        event.type === "model-switch" &&
        event.modelSwitch.from.targetId === "test-provider" &&
        event.modelSwitch.to.targetId === "backup-provider"
    )
  )
  const browserHistory = await rpc("messages", {
    ...browserScope,
    threadId: browserThread.id
  })
  assert.equal(
    browserHistory.messages.find(
      (message) => message.id === switchedBrowserTurn.runId
    ).content.metadata.modelSwitch.to.providerName,
    "备用 Provider"
  )
  const beforeBrowserFailure = tools.length
  const beforeBrowserFailureRequests = requests.length
  const wrappedNotFound = {
    type: "http-error",
    status: 502,
    message: "Upstream request failed",
    detail: "上游返回 HTTP 404"
  }
  plans.push(
    {
      type: "tool",
      name: "click_element",
      args: { target: { selector: "#save" } }
    },
    ...Array.from({ length: 6 }, () => wrappedNotFound)
  )
  await assert.rejects(
    rpc("run", {
      ...browserTurn,
      runId: randomUUID(),
      message: "点击后验证保存结果"
    }),
    /模型续答失败（本轮已有 1 次工具调用完成）：.*HTTP 404.*HTTP 502/
  )
  // 首次请求执行一次工具，续答请求失败后补发五次，内容始终一致。
  const failedContinuation = requests.slice(beforeBrowserFailureRequests + 1)
  assert.equal(failedContinuation.length, 6)
  for (const { payload } of failedContinuation.slice(1)) {
    assert.deepEqual(payload.input, failedContinuation[0].payload.input)
  }
  assert.equal(tools.length - beforeBrowserFailure, 1)

  const beforeBrowserRecovery = requests.length
  plans.push(
    ...Array.from({ length: 5 }, () => ({
      ...wrappedNotFound,
      status: 404
    })),
    { text: "第五次重试成功。" }
  )
  const recoveredBrowser = await rpc("run", {
    ...browserTurn,
    runId: randomUUID(),
    message: "继续检查结果"
  })
  assert.equal(recoveredBrowser.text, "第五次重试成功。")
  assert.equal(requests.length - beforeBrowserRecovery, 6)
  // 请求失败只结束本轮，已完成的操作不随下一轮自动执行。
  plans.push({ text: "可以在原会话继续。" })
  const resumedBrowser = await rpc("run", {
    ...browserTurn,
    runId: randomUUID(),
    message: "继续检查结果"
  })
  assert.equal(resumedBrowser.text, "可以在原会话继续。")
  assert.equal(tools.length - beforeBrowserFailure, 1)
  await rpc("delete-thread", { ...browserScope, threadId: browserThread.id })
  console.log(
    "Mastra 后台验证通过：NOVA/SIMO 长工具任务、模型切换历史、三协议工具循环与文件选区问答、安装目录隔离、流式回复、自动/手动压缩、摘要失败保留、重启恢复、跨会话公共记忆、停用注入和编辑冲突、取消与错误"
  )
} finally {
  clearTimeout(watchdog)
  if (child?.exitCode === null) await stopChild()
  for (const client of clients) client.destroy()
  server.closeAllConnections()
  await new Promise((resolve) => server.close(resolve))
  assert.equal(dirname(root), tmpdir())
  await rm(root, { recursive: true, force: true })
}
