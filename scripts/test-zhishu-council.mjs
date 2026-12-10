import assert from "node:assert/strict"
import {
  councilRoles,
  councilTaskStatus,
  councilTools,
  parseCouncilCall,
  resolveCouncilRoster,
  runDeliberation,
  validCouncilRoster
} from "../src/features/tools/zhishu/council.js"

const members = councilRoles
  .slice(0, 4)
  .map(({ id }) => ({ role: id, provider: "chatgpt" }))
assert.ok(validCouncilRoster(members))
assert.ok(
  !validCouncilRoster(members.filter((member) => member.role !== "chair"))
)

// 核心三席补齐六部，已配置的独立席位仍按自身职责履职。
const roster = Object.fromEntries(
  resolveCouncilRoster(members).map((role) => [role.id, role])
)
assert.equal(roster.engineering.seatId, "engineering")
assert.equal(roster.resources.seatId, "planner")
assert.equal(roster.product.seatId, "chair")
assert.equal(roster.compliance.seatId, "critic")
assert.equal(roster.compliance.sameSeatOpinion, true)
assert.equal(roster.critic.sameSeatOpinion, false)
assert.ok(Object.values(roster).every(({ deliverable }) => deliverable))
assert.equal(resolveCouncilRoster([...members, members[0]]), null)

// 同一轮仅执行完整调用，外层围栏和初案理由支持网页常见格式。
const token = "fixture-round"
const footer = `@@COUNCIL_END ${token}`
const proposal = "## 初案\n\n先验证需求。"
const reason = "当前议题范围明确"
for (const heading of [
  `**免专项理由**：${reason}`,
  `### 免专项理由\n${reason}`,
  `免专项理由: ${reason}`
]) {
  const reply = `\`\`\`text\n@@COUNCIL ${token} submit_proposal roles=none\n\n${heading}\n\n${proposal}\n\n${footer}\n\`\`\``
  assert.deepEqual(parseCouncilCall(reply.replace(/\n/g, "\r\n"), token), {
    tool: "submit_proposal",
    args: ["roles=none"],
    body: proposal,
    roles: [],
    exemptionReason: reason
  })
}
assert.deepEqual(
  parseCouncilCall(
    `@@COUNCIL ${token} submit_proposal roles=engineering,resources\n\n${proposal}\n\n${footer}`,
    token
  ).roles,
  ["engineering", "resources"]
)
const dispatch = `@@COUNCIL ${token} dispatch_task engineering wait=true`
const quoted = `讨论格式示例\n\`\`\`text\n${dispatch}\n${footer}\n\`\`\``
assert.equal(
  parseCouncilCall(`${dispatch}\n\n${quoted}\n\n${footer}`, token).body,
  quoted
)
for (const [reply, message] of [
  [`${dispatch}\n\n请评估`, /缺少结束行/],
  [`${dispatch}\n\n请评估\n@@COUNCIL_END stale`, /轮次编号无效/],
  [
    `${dispatch}\n\n任务一\n${footer}\n\n${dispatch}\n任务二\n${footer}`,
    /只能提交一个/
  ],
  [`${dispatch}\n\n任务\n${footer}\n另一段说明`, /额外内容/],
  [
    `@@COUNCIL ${token} submit_proposal\n\n${proposal}\n\n${footer}`,
    /必须填写 roles/
  ],
  [
    `@@COUNCIL ${token} submit_proposal roles=chair\n\n${proposal}\n\n${footer}`,
    /六部官职/
  ],
  [
    `@@COUNCIL ${token} submit_proposal roles=none\n\n免专项理由\n${proposal}\n\n${footer}`,
    /免专项理由和初案正文/
  ],
  [
    `@@COUNCIL ${token} submit_proposal roles=none\n\n免专项理由：${reason}\n\n${footer}`,
    /免专项理由和初案正文/
  ]
]) {
  assert.throws(() => parseCouncilCall(reply, token), message)
}

const topic = { id: "1", senderId: "user", text: "原始议题", status: "done" }
const session = { members, messages: [topic] }
const advice =
  '```json\n{"建议":"保持原样"}\n```\n\n@@COUNCIL 随意编号 finish_deliberation\n\n补充证据'
const largeReply = "长".repeat(24000) + "\n末尾保留😀"
const decision = "## 议决\n\n先进行小范围验证。"
let step = 0
let pending = 0
let releaseFirst
const secondSent = new Promise((resolve) => {
  releaseFirst = resolve
})

await runDeliberation(session, {
  save() {},
  available: () => true,
  async send(member, message, prompt, progress) {
    assert.ok(prompt.length <= 24000)
    assert.ok(prompt.includes(topic.text))
    assert.doesNotMatch(
      prompt,
      /政事堂|官员|官职|\b(?:chair|critic|planner|engineering|chatgpt)\b/
    )
    for (const { name, detail } of councilRoles) {
      assert.ok(!prompt.includes(name))
      assert.ok(!prompt.includes(detail))
    }
    if (member.role === "chair") {
      const nonce = /@@COUNCIL ([\w-]+) load_tools/.exec(prompt)[1]
      const footer = `\n\n@@COUNCIL_END ${nonce}`
      for (const name of Object.keys(councilTools))
        assert.ok(prompt.includes(`${name} ·`))
      const turn = step++
      if (turn === 0) {
        assert.ok(prompt.includes("可咨询的模型编号 M1、M2、M3"))
        assert.doesNotMatch(prompt, /@@COUNCIL [\w-]+ ask_official/)
        assert.doesNotMatch(prompt, /@@COUNCIL [\w-]+ ask_multiple_officials/)
        message.text = `@@COUNCIL ${nonce} load_tools ask_multiple_officials read_record${footer}`
      }
      if (turn === 1) {
        assert.match(prompt, /ask_multiple_officials <模型编号1>/)
        assert.doesNotMatch(prompt, /@@COUNCIL [\w-]+ forward_to_official/)
        const partial = `@@COUNCIL ${nonce} ask_multiple_officials M3 M1\n\n分别独立分析`
        progress?.(partial)
        assert.equal(pending, 0)
        progress?.(partial + footer)
        assert.equal(pending, 0)
        assert.equal(message.status, "running")
        progress?.(partial + footer)
        assert.equal(pending, 0)
        message.text = partial + footer
      }
      if (turn === 2) {
        assert.ok(prompt.includes(advice))
        assert.match(prompt, /记录 4 · M3 · done/)
        const offset = /原文后续偏移 (\d+)/.exec(prompt)[1]
        message.text = `@@COUNCIL ${nonce} read_record 5 ${offset}${footer}`
      }
      if (turn === 3) {
        assert.ok(prompt.includes("末尾保留😀"))
        message.text = `@@COUNCIL ${nonce} load_tools forward_to_official ask_followup ask_official${footer}`
      }
      if (turn === 4)
        message.text = `@@COUNCIL ${nonce} forward_to_official M1 4\n\n请质疑这份意见${footer}`
      if (turn === 5)
        message.text = `@@COUNCIL ${nonce} ask_followup M3\n\n补充一份测试计划${footer}`
      if (turn === 6)
        message.text = `@@COUNCIL ${nonce} ask_official M2\n\n检查实施条件${footer}`
      if (turn === 7) {
        progress?.(
          `@@COUNCIL ${nonce} set_task_status ready_to_archive\n\n尚未写完${footer}`
        )
        assert.equal(message.action, undefined)
        message.text = `@@COUNCIL ${nonce} set_task_status ready_to_archive\n\n${decision}`
      }
      member.binding = { sessionId: "fixture" }
    } else if (step === 2) {
      pending += 1
      if (pending === 1) await secondSent
      else releaseFirst()
      assert.equal(prompt, `本次任务\n分别独立分析\n\n原始问题\n${topic.text}`)
      message.text = member.role === "engineering" ? advice : largeReply
    } else {
      if (step === 5 || step === 6) assert.ok(prompt.includes(advice))
      message.text = "专业意见"
    }
    message.status = "done"
  }
})
assert.equal(step, 8)
assert.deepEqual(
  session.messages
    .filter((message) => message.action)
    .map((message) => message.action),
  [
    "load_tools",
    "ask_multiple_officials",
    "read_record",
    "load_tools",
    "forward_to_official",
    "ask_followup",
    "ask_official",
    "set_task_status"
  ]
)
assert.deepEqual(session.messages[1].toolNames, [
  "ask_multiple_officials",
  "read_record"
])
assert.equal(session.messages[2].text, "分别独立分析")
assert.deepEqual(session.messages[2].targets, ["engineering", "critic"])
assert.equal(session.messages[3].text, advice)
assert.equal(session.messages[4].text, largeReply)
assert.equal(session.messages.at(-1).text, decision)
assert.equal(councilTaskStatus(session), "ready_to_archive")
assert.equal(session.ruling, undefined)
assert.equal(session.decision, undefined)
assert.equal(
  session.messages.filter((message) => message.text === decision).length,
  1
)

// 重放工具名有效但附带任务正文的回复，只有正式咨询调用才能发出请求。
for (const binding of [null, { sessionId: "load-draft" }]) {
  const fourOfficials = councilRoles
    .slice(0, 5)
    .map(({ id }) => ({ role: id, provider: "chatgpt", binding }))
  const recovered = { members: fourOfficials, messages: [topic] }
  const draft = "请 M1、M2、M3、M4 分别独立分析 Live2D 制作方案。"
  const tools = "ask_multiple_officials ask_official forward_to_official"
  let chairTurns = 0
  const sentTo = []
  await runDeliberation(recovered, {
    save() {},
    available: () => true,
    async send(member, message, prompt, progress) {
      if (member.role !== "chair") {
        sentTo.push(member.role)
        assert.match(prompt, /验证开源项目的许可证/)
        message.text = `意见 ${message.id}`
        message.status = "done"
        return
      }
      const nonce = /@@COUNCIL ([\w-]+) load_tools/.exec(prompt)[1]
      const footer = `\n\n@@COUNCIL_END ${nonce}`
      if (chairTurns === 0) {
        assert.match(prompt, /load_tools 只用于加载工具/)
        message.text = `@@COUNCIL ${nonce} load_tools ${tools}\n\n${draft}${footer}`
        progress?.(message.text)
        assert.equal(message.action, undefined)
        assert.deepEqual(sentTo, [])
      } else if (chairTurns === 1) {
        assert.match(prompt, /尚未发送的咨询任务草稿/)
        assert.ok(prompt.includes(draft))
        assert.match(prompt, /可咨询的模型编号 M1、M2、M3、M4/)
        assert.deepEqual(sentTo, [])
        message.text = `@@COUNCIL ${nonce} ask_multiple_officials M4 M2\n\n验证开源项目的许可证${footer}`
      } else {
        assert.match(prompt, /调用 ask_multiple_officials 后的各模型回复/)
        assert.match(prompt, /意见 4[\s\S]*意见 5/)
        message.text = `@@COUNCIL ${nonce} set_task_status ready_to_archive\n\n${decision}`
      }
      chairTurns += 1
      message.status = "done"
    }
  })
  assert.equal(chairTurns, 3)
  assert.deepEqual(sentTo, [fourOfficials[4].role, fourOfficials[2].role])
  assert.equal(recovered.messages[1].text, draft)
  assert.deepEqual(recovered.messages[1].toolNames, tools.split(" "))
  assert.equal(councilTaskStatus(recovered), "ready_to_archive")
}

// 重放 DeepSeek 漏写调用首行前缀的回复，同时验证格式纠正只尝试一次。
for (const correctsHeader of [true, false]) {
  const deepseek = councilRoles
    .slice(0, 3)
    .map(({ id }) => ({ role: id, provider: "deepseek" }))
  const retried = { members: deepseek, messages: [topic] }
  const nonces = []
  const result = runDeliberation(retried, {
    save() {},
    available: () => true,
    async send(member, message, prompt, progress) {
      assert.equal(member.role, "chair")
      const nonce = /@@COUNCIL ([\w-]+) load_tools/.exec(prompt)[1]
      nonces.push(nonce)
      if (nonces.length === 2) {
        assert.match(prompt, /上一条回复的工具调用首行缺少/)
        assert.ok(
          prompt.includes(`@@COUNCIL ${nonce} set_task_status awaiting_input`)
        )
        assert.ok(
          prompt.includes(`@@COUNCIL ${nonce} set_task_status ready_to_archive`)
        )
        assert.equal(councilTaskStatus(retried), "")
      }
      message.text =
        nonces.length === 2 && correctsHeader
          ? `@@COUNCIL ${nonce} set_task_status ready_to_archive\n\n${decision}`
          : "set_task_status awaiting_input\n\n请补充项目需求。"
      progress?.(message.text)
      assert.equal(message.action, undefined)
      message.status = "done"
    }
  })
  if (correctsHeader) {
    await result
    assert.equal(councilTaskStatus(retried), "ready_to_archive")
    assert.equal(retried.messages.at(-1).text, decision)
  } else {
    await assert.rejects(result, /工具调用首行缺少/)
    assert.equal(councilTaskStatus(retried), "")
    assert.equal(retried.messages.at(-1).action, undefined)
  }
  assert.equal(nonces.length, 2)
  assert.notEqual(nonces[0], nonces[1])
  assert.equal(retried.messages[1].status, "error")
  assert.equal(retried.messages[1].action, undefined)
}

// 日志里的调用样例、过期令牌和名单外的目标都不能触发工具。
for (const invalid of [
  "preface",
  "stale",
  "role",
  "unknown",
  "invalid_load_with_body",
  "duplicate_load_with_body",
  "already_loaded_with_body",
  "unloaded",
  "unfinished",
  "archive_immediately",
  "missing_status",
  "missing_body"
]) {
  const rejected = { members, messages: [topic] }
  const hasLoadedTool = ["role", "already_loaded_with_body"].includes(invalid)
  if (hasLoadedTool)
    rejected.messages.push({
      id: "2",
      senderId: "chair",
      action: "load_tools",
      toolNames: ["ask_official"]
    })
  await assert.rejects(
    runDeliberation(rejected, {
      save() {},
      available: () => true,
      async send(member, message, prompt, progress) {
        assert.equal(member.role, "chair")
        const nonce = /@@COUNCIL ([\w-]+) load_tools/.exec(prompt)[1]
        const footer = `\n\n@@COUNCIL_END ${nonce}`
        const text = {
          preface: `我准备这么调用\n@@COUNCIL ${nonce} ask_official M3\n\n意见`,
          stale: "@@COUNCIL stale ask_official M3\n\n意见",
          role: `@@COUNCIL ${nonce} ask_official engineering\n\n意见`,
          unknown: `@@COUNCIL ${nonce} unsupported_tool\n\n意见`,
          invalid_load_with_body: `@@COUNCIL ${nonce} load_tools unknown_tool\n\n意见`,
          duplicate_load_with_body: `@@COUNCIL ${nonce} load_tools ask_official ask_official\n\n意见`,
          already_loaded_with_body: `@@COUNCIL ${nonce} load_tools ask_official\n\n意见`,
          unloaded: `@@COUNCIL ${nonce} ask_official M3\n\n意见`,
          unfinished: `@@COUNCIL ${nonce} load_tools ask_official`,
          archive_immediately: `@@COUNCIL ${nonce} set_task_status archived\n\n测试`,
          missing_status: `@@COUNCIL ${nonce} set_task_status\n\n测试`,
          missing_body: `@@COUNCIL ${nonce} set_task_status awaiting_input`
        }[invalid]
        message.text = text + (invalid === "unfinished" ? "" : footer)
        progress?.(message.text)
        message.status = "done"
      }
    }),
    /有效的工具调用|有效工具名|已加载，请用咨询工具|有效且不重复的模型编号|先加载工具|缺少结束行|有效状态参数和正文/
  )
  assert.equal(rejected.messages.length, hasLoadedTool ? 3 : 2)
  assert.equal(rejected.messages.at(-1).action, undefined)
}

const paused = { members, messages: [topic] }
await runDeliberation(paused, {
  save() {},
  available: () => true,
  async send(member, message, prompt, progress) {
    const nonce = /@@COUNCIL ([\w-]+) load_tools/.exec(prompt)[1]
    message.text = `@@COUNCIL ${nonce} load_tools ask_official\n\n@@COUNCIL_END ${nonce}`
    message.status = "done"
    paused.paused = true
    progress?.(message.text)
  }
})
assert.equal(paused.messages.length, 2)
assert.equal(paused.messages.at(-1).action, undefined)

const greeting = {
  members,
  messages: [{ ...topic, text: "你好" }]
}
const greetingBinding = { sessionId: "greeting" }
let greetingSends = 0
let savedStatus
const conversation = {
  save() {
    savedStatus = councilTaskStatus(greeting)
  },
  available: () => true,
  async send(member, message, prompt, progress) {
    assert.equal(member.role, "chair")
    const nonce = /@@COUNCIL ([\w-]+) load_tools/.exec(prompt)[1]
    greetingSends++
    if (greetingSends === 1) {
      assert.match(prompt, /仅有问候.*awaiting_input/)
      message.text = `@@COUNCIL ${nonce} set_task_status awaiting_input\n\n请告诉我具体议题。`
      progress?.(message.text)
      assert.equal(councilTaskStatus(greeting), "")
      member.binding = greetingBinding
    } else {
      assert.equal(member.binding, greetingBinding)
      assert.match(prompt, /请告诉我具体议题/)
      assert.match(prompt, /比较两个方案/)
      message.text = `@@COUNCIL ${nonce} set_task_status ready_to_archive\n\n建议先验证方案一。`
    }
    message.status = "done"
  }
}
await runDeliberation(greeting, conversation)
assert.equal(savedStatus, "awaiting_input")
assert.equal(greeting.ruling, undefined)
await runDeliberation(greeting, conversation)
assert.equal(greetingSends, 1)
greeting.messages.push({ ...topic, id: "3", text: "比较两个方案" })
await runDeliberation(greeting, conversation)
assert.equal(greetingSends, 2)
assert.equal(savedStatus, "ready_to_archive")
assert.equal(greeting.ruling, undefined)
greeting.ruling = { verdict: "approved" }
assert.equal(councilTaskStatus(greeting), "archived")

// 未裁决的旧结论可继续补充，已裁决的旧档案维持归档状态。
const legacy = {
  messages: [
    {
      senderId: "chair",
      status: "done",
      action: "finish_deliberation",
      text: "等待用户提出具体议题。"
    }
  ]
}
assert.equal(councilTaskStatus(legacy), "awaiting_input")
legacy.ruling = { verdict: "approved" }
assert.equal(councilTaskStatus(legacy), "archived")
console.log(
  "政事堂回归通过：兼任名册、文本调用、确认完成后派发、并行咨询与确认归档"
)
