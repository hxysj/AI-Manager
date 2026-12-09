import assert from "node:assert/strict"
import {
  advanceCouncil,
  assignDuties,
  councilMessages,
  councilRoles,
  councilSteps,
  readCouncilArtifact,
  restoreCouncilFraming,
  validCouncilRoster
} from "../src/features/tools/zhishu/council.js"

// 所有编制共用同一剧本，重点验证兼任、独立审核、阶段门槛与授权执行。
for (let count = 3; count <= 9; count += 1) {
  const members = councilRoles
    .slice(0, count)
    .map(({ id }) => ({ role: id, provider: "chatgpt" }))
  assert.ok(validCouncilRoster(members))
  const duties = assignDuties(members)
  assert.equal(new Set(duties.map((item) => item.id)).size, 9)
  assert.equal(
    duties.find((item) => item.id === "engineering").owner,
    count === 3 ? "planner" : "engineering"
  )
  const session = {
    members,
    duties,
    stage: "framing",
    decree: { issue: "确定实施方案", goal: "", constraints: "预算 50 元" },
    artifacts: {},
    stageOutputs: {},
    execution: { results: [] }
  }
  const seen = ["decree"]
  const complete = (phase, dataFor) => {
    const messages = councilMessages(session)
    assert.ok(messages.length)
    assert.ok(messages.every((item) => item.phase === phase))
    for (const item of messages) {
      // 发给网页的文本只描述任务，议事职位用于本地调度。
      assert.doesNotMatch(item.text, /你是|中书令|侍中|尚书|宰相|门下/)
      const data = dataFor(item)
      session.stageOutputs[item.role] = readCouncilArtifact(
        session,
        item,
        phase === "framing" ? data : JSON.stringify(data)
      )
    }
    if (!seen.includes(session.stage)) seen.push(session.stage)
    advanceCouncil(session, phase)
  }
  const coverage = (item) =>
    duties
      .filter((duty) => duty.owner === item.role)
      .map((duty) => ({
        id: duty.id,
        status: "addressed",
        finding: "已分析"
      }))
  // 立题正文与分派单独读取，后续按原有议事环节和分派顺序发送。
  const framing = "# 立题\n确定方案，并检查预算约束。"
  const recipients = members.map(({ role }) => role).reverse()
  const tasks = recipients.map((role, index) => ({
    role,
    respondTo: recipients[(index + 1) % count],
    question: "分析边界",
    output: "交付检查结果"
  }))
  const message = councilMessages(session)[0]
  assert.match(message.text, /chair（主持提案/)
  assert.match(message.text, /role（任务编号）/)
  const reply = `${framing}\n\n\`\`\`json\n${JSON.stringify({ tasks })}\n\`\`\``
  assert.deepEqual(
    councilMessages(session).map((item) => item.role),
    ["chair"]
  )
  assert.throws(
    () =>
      readCouncilArtifact(
        session,
        message,
        JSON.stringify({ brief: framing, tasks: tasks.slice(1) })
      ),
    /覆盖所有/
  )
  complete("framing", () => reply)
  assert.equal(session.artifacts.framing.chair.document, framing)
  assert.equal(session.stage, "memorial")
  assert.deepEqual(
    councilMessages(session).map((item) => item.role),
    recipients
  )
  assert.ok(
    councilMessages(session).every((item) => item.text.includes(framing))
  )
  assert.ok(
    councilMessages(session).every(
      (item) =>
        item.text.includes("分析边界") && item.text.includes("交付检查结果")
    )
  )
  complete("memorial", (item) => ({
    position: "初步意见",
    evidence: "依据",
    uncertainty: "待确认",
    duties: coverage(item)
  }))
  assert.deepEqual(
    councilMessages(session).map((item) => item.role),
    recipients
  )
  assert.ok(
    councilMessages(session).every((item) => item.text.includes("初步意见"))
  )
  complete("conference", (item) => ({
    arguments: "论证",
    objections: "质疑",
    comparison: "比较",
    duties: coverage(item)
  }))
  complete("factcheck", () => ({
    summary: "核查完成",
    facts: [
      {
        claim: "预算有约束",
        status: "verified",
        note: "来自旨意",
        source: "预算 50 元"
      },
      {
        claim: "外部报告已证实",
        status: "verified",
        note: "缺少原文",
        source: "编造来源"
      }
    ]
  }))
  assert.equal(session.artifacts.factcheck.critic.facts[1].status, "unverified")
  complete("deliberation", () => ({
    proposal: "方案",
    alternatives: "备选",
    rationale: "理由",
    disagreements: "异议",
    limitations: "限制"
  }))
  const reviewRoles = councilMessages(session).map((item) => item.role)
  assert.ok(reviewRoles.includes(count < 7 ? "critic" : "risk"))
  assert.ok(reviewRoles.includes(count < 8 ? "planner" : "compliance"))
  complete("reviewChecks", () => ({
    assessment: "复核意见",
    mitigation: "整改措施"
  }))
  assert.deepEqual(
    councilMessages(session).map((item) => item.role),
    ["critic"]
  )
  complete("review", () => ({ verdict: "revise", reason: "需补证据" }))
  assert.equal(session.stage, "review")
  assert.deepEqual(
    councilMessages(session).map((item) => item.role),
    ["critic"]
  )
  complete("review", () => ({ verdict: "pass", reason: "已检查" }))
  complete("planning", () => ({
    sequence: "实施步骤",
    resources: "预算",
    tasks: [
      {
        kind: "text",
        title: "草拟文档",
        scope: "文本交付",
        acceptance: "含验收条款"
      }
    ]
  }))
  complete("decision", () => ({ document: "# 议决书", limitations: "待验证" }))
  assert.equal(session.stage, "approval")
  assert.deepEqual(councilMessages(session), [])
  seen.push("approval")
  session.ruling = {
    verdict: "approved",
    tasks: session.artifacts.planning.planner.tasks
  }
  session.stage = "execution"
  session.execution.activeId = "1"
  assert.deepEqual(councilMessages(session), [])
  session.execution.authorized = [{ id: "1" }]
  complete("execution", () => ({
    delivery: "文档正文",
    log: "完成草拟",
    limitations: "待审核"
  }))
  session.stage = "archive"
  complete("archive", () => ({
    acceptance: "已对照交付物",
    openIssues: "无",
    verdict: "pass",
    tasks: [{ id: "1", status: "accepted", note: "符合条款" }]
  }))
  assert.equal(session.stage, "archived")
  assert.deepEqual(
    seen,
    councilSteps.map(([id]) => id)
  )
}

const securityRoster = ["chair", "critic", "planner", "risk"].map((role) => ({
  role,
  provider: "chatgpt"
}))
assert.ok(validCouncilRoster(securityRoster))
assert.equal(
  assignDuties(securityRoster).find((item) => item.id === "risk").owner,
  "risk"
)
assert.ok(
  !validCouncilRoster(securityRoster.filter((item) => item.role !== "chair"))
)

// 网页回复可以混排说明和结构化产物，花括号与引号也可以出现在文本字段中。
const review = { verdict: "pass", reason: '已核对 "方案 {甲}" 和路径 \\A' }
const reviewJson = JSON.stringify(review, null, 2)
const reviewMessage = { phase: "review" }
for (const reply of [
  `审核说明\n\n\`\`\`json\n${reviewJson}\n\`\`\`\n\n补充说明`,
  `审核说明\n\n\`\`\`\n${reviewJson}\n\`\`\`\n\n补充说明`,
  `审核说明\n\n${reviewJson}\n\n补充说明`
]) {
  assert.deepEqual(readCouncilArtifact({}, reviewMessage, reply), review)
}
assert.throws(
  () => readCouncilArtifact({}, reviewMessage, "审核通过，理由见上文。"),
  /回复缺少可读取的 JSON 产物/
)
assert.throws(
  () =>
    readCouncilArtifact(
      {},
      reviewMessage,
      `审核说明\n${reviewJson.slice(0, -1)}`
    ),
  /回复缺少可读取的 JSON 产物/
)
assert.throws(
  () =>
    readCouncilArtifact(
      {},
      reviewMessage,
      '审核说明\n```json\n{"reason":"待审核"}\n```\n补充说明'
    ),
  /缺少有效的审核或验收结论/
)

// 旧回复中的约束数组和 speaker 可转换成原议事流程使用的字段。
const oldSession = {
  stage: "framing",
  members: securityRoster,
  duties: assignDuties(securityRoster),
  decree: { issue: "旧议题" },
  artifacts: {},
  stageOutputs: {}
}
const oldAnswer = {
  role: "chair",
  status: "error",
  error: "必填产物不完整（brief、constraints）",
  text: JSON.stringify({
    brief: "已写立题正文",
    constraints: ["约束一", "约束二"],
    tasks: securityRoster.map(({ role }, index) => ({
      speaker: role,
      role: "官员职责描述",
      respondTo: securityRoster[(index + 1) % securityRoster.length].role,
      question: "分析边界",
      output: "交付检查结果"
    }))
  })
}
const oldTurns = [
  { stage: "framing", answers: [oldAnswer] },
  {
    stage: "framing",
    answers: [{ role: "chair", status: "error", text: "", error: "连接失败" }]
  }
]
restoreCouncilFraming(oldSession, oldTurns)
assert.equal(oldAnswer.status, "done")
assert.equal(oldAnswer.error, "")
assert.equal(oldSession.artifacts.framing.chair.constraints, "约束一\n约束二")
assert.equal(oldSession.stage, "memorial")
assert.deepEqual(
  councilMessages(oldSession).map((item) => item.role),
  securityRoster.map((member) => member.role)
)
assert.ok(councilMessages(oldSession)[0].text.includes("已写立题正文"))
assert.ok(councilMessages(oldSession)[0].text.includes("约束一\n约束二"))

// 读取历史记录时，因 JSON 包装被拒绝的立题可用原回复恢复。
const recoveredSession = { ...oldSession, stage: "framing", artifacts: {} }
const { tasks: recoveredTasks } = oldSession.artifacts.framing.chair
const recoveredAnswer = {
  role: "chair",
  status: "error",
  error: "回复缺少可读取的 JSON 产物，请重试该官员的任务。",
  text: `# 立题正文\n\n\`\`\`json\n${JSON.stringify({ tasks: recoveredTasks })}\n\`\`\`\n\n补充正文`
}
restoreCouncilFraming(recoveredSession, [
  { stage: "framing", answers: [recoveredAnswer] }
])
assert.equal(recoveredSession.stage, "memorial")
assert.equal(recoveredAnswer.status, "done")
assert.equal(
  recoveredSession.artifacts.framing.chair.document,
  "# 立题正文\n\n补充正文"
)
assert.ok(councilMessages(recoveredSession)[0].text.includes("补充正文"))

oldSession.artifacts.framing.chair.document = "字".repeat(24000)
const longMessage = councilMessages(oldSession)[0].text
assert.equal(longMessage.length, 24000)
assert.ok(longMessage.endsWith("（节选，完整内容见议事记录）\n</议题说明>"))
console.log("政事堂回归通过：混排回复提取、旧回复恢复、议事顺序与授权门槛")
