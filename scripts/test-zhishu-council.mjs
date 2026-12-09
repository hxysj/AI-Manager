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

// 主流程使用官员实际回复的标题和表格，独立验证解析约定。
const sections = (entries) =>
  Object.entries(entries)
    .map(([title, body]) => `## ${title}\n\n${body}`)
    .join("\n\n")
const table = (title, headers, rows) =>
  `## ${title}\n\n${[headers, headers.map(() => "---"), ...rows]
    .map((cells) => `| ${cells.join(" | ")} |`)
    .join("\n")}`
const assignments = (document, rows) =>
  `${document}\n\n${table(
    "任务分派",
    ["任务编号", "参考任务", "问题", "交付要求"],
    rows.map(({ role, respondTo, question, output }) => [
      `\`${role}\``,
      respondTo,
      question,
      output
    ])
  )}`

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
  const complete = (phase, replyFor) => {
    const messages = councilMessages(session)
    assert.ok(messages.length)
    assert.ok(messages.every((item) => item.phase === phase))
    for (const item of messages) {
      // 发给网页的文本只描述任务，议事职位用于本地调度。
      assert.doesNotMatch(item.text, /你是|中书令|侍中|尚书|宰相|门下/)
      assert.match(item.text, /直接用 Markdown 回复/)
      assert.doesNotMatch(item.text, /```json|输出\s*JSON/i)
      session.stageOutputs[item.role] = readCouncilArtifact(
        session,
        item,
        replyFor(item)
      )
    }
    if (!seen.includes(session.stage)) seen.push(session.stage)
    advanceCouncil(session, phase)
  }
  const coverage = (item) =>
    duties
      .filter((duty) => duty.owner === item.role)
      .map((duty) => [duty.id, "已处理", "已分析"])
  const dutyTable = (rows) =>
    table("职能结论", ["职能编号", "状态", "结论"], rows)
  // 立题正文与分派单独读取，后续按原有议事环节和分派顺序发送。
  const framing =
    "# 立题\n确定方案，并检查预算约束。\n\n```md\n## 任务分派\n正文里的例子\n```"
  const recipients = members.map(({ role }) => role).reverse()
  const tasks = recipients.map((role, index) => ({
    role,
    respondTo: recipients[(index + 1) % count],
    question: "分析边界 A \\| B",
    output: "交付检查结果"
  }))
  const message = councilMessages(session)[0]
  assert.match(message.text, /chair（主持提案/)
  assert.match(
    message.text,
    /## 任务分派\n\| 任务编号 \| 参考任务 \| 问题 \| 交付要求 \|/
  )
  const reply = assignments(framing, tasks)
  assert.deepEqual(
    councilMessages(session).map((item) => item.role),
    ["chair"]
  )
  assert.throws(
    () =>
      readCouncilArtifact(
        session,
        message,
        assignments(framing, tasks.slice(1))
      ),
    /覆盖所有/
  )
  complete("framing", () => reply)
  assert.equal(session.artifacts.framing.chair.document, framing)
  assert.equal(
    session.artifacts.framing.chair.tasks[0].question,
    "分析边界 A | B"
  )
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
  const dutyMessage = councilMessages(session).find(
    ({ role }) => role === "planner"
  )
  const items = coverage(dutyMessage)
  const response = sections({
    初步观点: "初步意见",
    依据: "依据",
    待核实事项: "待确认"
  })
  assert.ok(
    dutyMessage.text.includes(
      `职能编号必须各出现一次：${items.map(([id]) => id).join("、")}。`
    )
  )
  assert.throws(
    () => readCouncilArtifact(session, dutyMessage, response),
    /缺少职能结论.*planner/
  )
  assert.throws(
    () =>
      readCouncilArtifact(
        session,
        dutyMessage,
        `${response}\n\n${dutyTable(items.concat([items.at(-1)]))}`
      ),
    new RegExp(`重复.*${items.at(-1)[0]}`)
  )
  assert.throws(
    () =>
      readCouncilArtifact(
        session,
        dutyMessage,
        `${response}\n\n${dutyTable([...items.slice(1), ["unexpected", "已处理", "已分析"]])}`
      ),
    /缺少.*planner.*未分配.*unexpected/
  )
  assert.equal(
    readCouncilArtifact(
      session,
      dutyMessage,
      `${response}\n\n${dutyTable(items.map(([id]) => [id, "不适用", "本题不涉及"]))}`
    ).duties[0].status,
    "not_applicable"
  )
  complete("memorial", (item) => `${response}\n\n${dutyTable(coverage(item))}`)
  assert.deepEqual(
    councilMessages(session).map((item) => item.role),
    recipients
  )
  assert.ok(
    councilMessages(session).every((item) => item.text.includes("初步意见"))
  )
  complete(
    "conference",
    (item) =>
      `${sections({ 专业论证: "论证", 质疑记录: "质疑", 方案比较: "比较" })}\n\n${dutyTable(coverage(item))}`
  )
  complete(
    "factcheck",
    () =>
      `## 核查结论\n\n核查完成\n\n${table(
        "事实核查",
        ["状态", "说明", "证据摘录", "待核实事实"],
        [
          ["**已验证**", "来自旨意", "预算 50 元", "预算有约束"],
          ["已验证", "引文不在原文", "编造来源", "外部报告已证实"],
          ["未验证", "缺少原文", "", "暂无外部证据"]
        ]
      )}`
  )
  const facts = session.artifacts.factcheck.critic.facts
  assert.equal(facts[0].status, "verified")
  assert.equal(facts[1].status, "unverified")
  assert.deepEqual(facts[2], {
    claim: "暂无外部证据",
    status: "unverified",
    source: "",
    note: "缺少原文"
  })
  complete("deliberation", () =>
    sections({
      候选方案: "方案",
      备选方案: "备选",
      取舍依据: "理由",
      争议清单: "异议",
      待核实与能力限制: "限制"
    })
  )
  const reviewRoles = councilMessages(session).map((item) => item.role)
  assert.ok(reviewRoles.includes(count < 7 ? "critic" : "risk"))
  assert.ok(reviewRoles.includes(count < 8 ? "planner" : "compliance"))
  complete("reviewChecks", () =>
    sections({ 复核意见: "复核意见", 应对措施: "整改措施" })
  )
  assert.deepEqual(
    councilMessages(session).map((item) => item.role),
    ["critic"]
  )
  complete("review", () =>
    sections({ 审核结论: "退回修改", 审核理由: "需补证据" })
  )
  assert.equal(session.stage, "review")
  assert.deepEqual(
    councilMessages(session).map((item) => item.role),
    ["critic"]
  )
  complete("review", () =>
    sections({ 审核结论: "**通过**", 审核理由: "已检查" })
  )
  complete(
    "planning",
    () =>
      `${sections({ 实施路径: "实施步骤", 资源安排: "预算" })}\n\n${table(
        "实施任务",
        ["任务", "范围", "验收标准", "执行方式"],
        [
          ["草拟文档", "文本交付", "含验收条款", "文本"],
          ["发送文档", "外部系统", "确认收到", "外部"]
        ]
      )}`
  )
  const decision = "### 方案\n\n完整正文\n\n### 验收\n\n检查条款"
  complete("decision", () =>
    sections({ 议决书: decision, 待核实与能力限制: "待验证" })
  )
  assert.equal(session.artifacts.decision.chair.document, decision)
  assert.equal(session.stage, "approval")
  assert.deepEqual(councilMessages(session), [])
  seen.push("approval")
  session.ruling = {
    verdict: "approved",
    tasks: session.artifacts.planning.planner.tasks
  }
  session.stage = "execution"
  assert.equal(session.ruling.tasks[1].kind, "external")
  session.execution.activeId = "2"
  session.execution.authorized = [{ id: "2" }]
  assert.deepEqual(councilMessages(session), [])
  session.execution.activeId = "1"
  assert.deepEqual(councilMessages(session), [])
  session.execution.authorized = [{ id: "1" }]
  complete("execution", () =>
    sections({
      交付物: "文档正文",
      执行日志: "完成草拟",
      待核实与能力限制: "待审核"
    })
  )
  session.stage = "archive"
  session.execution.results.push({ id: "2", status: "skipped" })
  complete(
    "archive",
    () =>
      `${sections({ 验收结论: "已对照交付物", 待处理事项: "无", 总体结论: "通过" })}\n\n${table(
        "验收明细",
        ["任务编号", "状态", "说明"],
        [
          ["1", "通过", "符合条款"],
          ["2", "已跳过", "用户登记跳过"]
        ]
      )}`
  )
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
assert.deepEqual(
  readCouncilArtifact(
    {},
    reviewMessage,
    `### **审核结论**\r\n\r\n\`通过\`\r\n\r\n## 审核理由\r\n\r\n${review.reason}`
  ),
  review
)
const reasonWithExample =
  '原因如下\n\n```json\n{"verdict":"revise","reason":"仅为示例"}\n```\n\n> ## 审核结论\n> 退回修改'
assert.deepEqual(
  readCouncilArtifact(
    {},
    reviewMessage,
    sections({ 审核结论: "通过", 审核理由: reasonWithExample })
  ),
  { verdict: "pass", reason: reasonWithExample }
)
for (const reply of [
  reviewJson,
  `\`\`\`json\n${reviewJson}\n\`\`\``,
  `审核说明\n\n\`\`\`json\n${reviewJson}\n\`\`\`\n\n补充说明`,
  `审核说明\n\n\`\`\`\n${reviewJson}\n\`\`\`\n\n补充说明`,
  `审核说明\n\n${reviewJson}\n\n补充说明`
]) {
  assert.deepEqual(readCouncilArtifact({}, reviewMessage, reply), review)
}
assert.throws(
  () => readCouncilArtifact({}, reviewMessage, "审核通过，理由见上文。"),
  /缺少可读取的议事内容/
)
assert.throws(
  () =>
    readCouncilArtifact(
      {},
      reviewMessage,
      `审核说明\n${reviewJson.slice(0, -1)}`
    ),
  /缺少可读取的议事内容/
)
assert.throws(
  () => readCouncilArtifact({}, reviewMessage, sections({ 审核结论: "通过" })),
  /缺少审核理由/
)
assert.throws(
  () =>
    readCouncilArtifact({}, reviewMessage, sections({ 审核理由: "待审核" })),
  /缺少有效的审核或验收结论/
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
  text: `# 立题正文\n\n## 任务分派\n\n\`\`\`json\n${JSON.stringify({ tasks: recoveredTasks })}\n\`\`\`\n\n补充正文`
}
restoreCouncilFraming(recoveredSession, [
  { stage: "framing", answers: [recoveredAnswer] }
])
assert.equal(recoveredSession.stage, "memorial")
assert.equal(recoveredAnswer.status, "done")
assert.equal(
  recoveredSession.artifacts.framing.chair.document,
  "# 立题正文\n\n## 任务分派\n\n补充正文"
)
assert.ok(councilMessages(recoveredSession)[0].text.includes("补充正文"))

const markdownSession = { ...oldSession, stage: "framing", artifacts: {} }
const markdownAnswer = {
  role: "chair",
  status: "error",
  error: "回复缺少可读取的议事内容，请按本阶段要求填写标题。",
  text: assignments("已写立题正文", recoveredTasks)
}
restoreCouncilFraming(markdownSession, [
  { stage: "framing", answers: [markdownAnswer] }
])
assert.equal(markdownSession.stage, "memorial")
assert.equal(markdownAnswer.status, "done")

oldSession.artifacts.framing.chair.document = "字".repeat(24000)
const longMessage = councilMessages(oldSession)[0].text
assert.equal(longMessage.length, 24000)
assert.ok(longMessage.endsWith("（节选，完整内容见议事记录）\n</议题说明>"))
console.log("政事堂回归通过：Markdown 阶段推进、旧回复恢复、议事顺序与授权门槛")
