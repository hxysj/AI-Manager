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

const selectedRoles = {
  5: ["engineering", "planner"],
  6: ["planner"]
}

// 同一剧本覆盖全员、部分官员和单个官员参与奏议的情况。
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
    decree: {
      issue: "确定实施方案",
      goal: "",
      constraints: "预算 50 元",
      references: "参考观点建议追加经费"
    },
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
      assert.doesNotMatch(item.text, /^目标：/m)
      assert.match(item.text, /^约束：预算 50 元$/m)
      assert.match(
        item.text,
        /<\/用户需求>\n\n### 策问参考（已采纳的 AI 观点）\n参考观点建议追加经费/
      )
      assert.ok(item.text.length <= 24000)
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
  const recipients =
    selectedRoles[count] ?? members.map(({ role }) => role).reverse()
  const tasks = recipients.map((role, index) => ({
    role,
    respondTo:
      recipients.length > 1 ? recipients[(index + 1) % recipients.length] : "",
    question: "分析边界 A \\| B",
    output: "交付检查结果"
  }))
  const message = councilMessages(session)[0]
  if (count === 3) {
    const [withoutExtras] = councilMessages({
      ...session,
      decree: { issue: "字".repeat(6000), goal: " ", constraints: "" }
    })
    assert.ok(
      withoutExtras.text.includes(
        `<用户需求>\n${"字".repeat(6000)}\n</用户需求>`
      )
    )
    assert.doesNotMatch(withoutExtras.text, /### 策问参考/)
  }
  assert.match(
    message.text,
    /### 任务编号和工作范围\n\n\| 任务编号 \| 工作范围 \|\n\| --- \| --- \|\n\| chair \| 主持提案/
  )
  const catalog = message.text
    .split("### 任务编号和工作范围\n\n")[1]
    .split("\n\n")[0]
  assert.deepEqual(
    catalog
      .split("\n")
      .slice(2)
      .map((row) => row.split("|")[1].trim()),
    members.map(({ role }) => role)
  )
  // 立题只用表格列出任务编号，兼任职能归入对应官员的工作范围。
  assert.ok(message.text.endsWith(catalog))
  if (count === 4) assert.match(catalog, /\| chair \| 主持提案、需求产品 \|/)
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
    () => readCouncilArtifact(session, message, assignments(framing, [])),
    /至少.*一项/
  )
  if (count === 5) {
    const partial = readCouncilArtifact(
      session,
      message,
      assignments(framing, [
        tasks[0],
        { ...tasks[1], respondTo: "chair", output: "" }
      ])
    )
    assert.equal(partial.tasks[1].respondTo, "")
    assert.equal(partial.tasks[1].question, "分析边界 A | B")
    assert.throws(
      () =>
        readCouncilArtifact(
          session,
          message,
          assignments(framing, [tasks[0], tasks[0]])
        ),
      /engineering.*重复/
    )
  }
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
  if (count === 4) {
    const chairMessage = councilMessages(session).find(
      ({ role }) => role === "chair"
    )
    assert.match(
      chairMessage.text,
      /product 需求产品（需求分析、产品体验与规范）/
    )
  }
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
  const dutyRows = readCouncilArtifact(
    session,
    dutyMessage,
    `${response}\n\n${dutyTable([items[0], ["unexpected", "已处理", "已分析"]])}`
  )
  assert.deepEqual(
    dutyRows.duties.map(({ id }) => id),
    [items[0][0]]
  )
  assert.equal(
    readCouncilArtifact(
      session,
      dutyMessage,
      `${response}\n\n${dutyTable(items.map(([id]) => [id, "不适用", "本题不涉及"]))}`
    ).duties[0].status,
    "not_applicable"
  )
  complete("memorial", (item) => `${item.role} 初步意见：先确认预算，再推进。`)
  assert.deepEqual(
    councilMessages(session).map((item) => item.role),
    recipients
  )
  assert.ok(
    councilMessages(session).every((item, index) =>
      item.text.includes(`${tasks[index].respondTo || item.role} 初步意见`)
    )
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
          ["未验证", "缺少原文", "", "暂无外部证据"],
          ["已验证", "仅来自 AI 观点", "参考观点建议追加经费", "额外经费"]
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
  assert.equal(facts[3].status, "unverified")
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
  assert.match(
    councilMessages(session)[0].text,
    /审核结论：通过.*审核结论：退回修改/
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
  complete("decision", () => decision)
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
  assert.match(councilMessages(session)[0].text, /### 已授权的文本任务/)
  complete("execution", () => sections({ 交付物: "文档正文" }))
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
  if (count === 3) {
    const noExecution = councilMessages({
      ...session,
      stage: "archive",
      ruling: { ...session.ruling, tasks: [] },
      execution: { results: [] }
    })
    assert.ok(noExecution.length)
    for (const { text } of noExecution) {
      assert.match(text, /本次没有执行记录/)
      assert.doesNotMatch(text, /^## 验收明细|\[\]/m)
    }
  }
  assert.deepEqual(
    seen,
    councilSteps.map(([id]) => id)
  )
}

// 计划按实际需要拆分，缺少执行细节时也保留可用内容。
const planningMessage = { phase: "planning" }
const longPlan = readCouncilArtifact(
  {},
  planningMessage,
  `${sections({ 实施路径: "分批推进", 资源安排: "按需申请" })}\n\n${table(
    "实施任务",
    ["任务", "范围", "验收标准", "执行方式"],
    [
      ["起草方案", "", "", "文本"],
      ["现场核对", "检查设备", "", "现场"],
      ...Array.from({ length: 12 }, (_, i) => [`后续任务 ${i + 1}`, "", "", ""])
    ]
  )}`
)
assert.equal(longPlan.tasks.length, 14)
assert.deepEqual(longPlan.tasks[0], {
  id: "1",
  title: "起草方案",
  scope: "未注明",
  acceptance: "未注明",
  kind: "text"
})
assert.ok(longPlan.tasks.slice(1).every(({ kind }) => kind === "external"))
const titleOnlyPlan = readCouncilArtifact(
  {},
  planningMessage,
  table("实施任务", ["任务"], [["梳理需求"]])
)
assert.equal(titleOnlyPlan.tasks[0].title, "梳理需求")
assert.equal(titleOnlyPlan.tasks[0].kind, "external")

const prosePlan = "先评估需求，再由业务方确认实施范围。"
assert.deepEqual(readCouncilArtifact({}, planningMessage, prosePlan), {
  document: prosePlan,
  tasks: []
})
const emptyArchive = readCouncilArtifact(
  { execution: { results: [] } },
  { phase: "archive" },
  sections({ 验收结论: "无登记任务", 待处理事项: "无", 总体结论: "通过" })
)
assert.deepEqual(emptyArchive.tasks, [])

const manyFacts = readCouncilArtifact(
  { decree: { issue: "预算已登记" } },
  { phase: "factcheck" },
  table(
    "事实核查",
    ["待核实事实", "状态"],
    Array.from({ length: 25 }, (_, index) => [`事实 ${index + 1}`, "待确认"])
  )
)
assert.equal(manyFacts.facts.length, 25)
assert.ok(manyFacts.facts.every(({ status }) => status === "unverified"))
assert.equal(
  readCouncilArtifact({}, { phase: "factcheck" }, "暂时没有可核查的事实。")
    .document,
  "暂时没有可核查的事实。"
)

// 遗漏或冲突的验收项仍保留执行记录，结果按未验证处理。
const partialArchive = readCouncilArtifact(
  {
    execution: {
      results: [
        { id: "1", status: "delivered" },
        { id: "2", status: "skipped" },
        { id: "3", status: "delivered" },
        { id: "4", status: "delivered" }
      ]
    }
  },
  { phase: "archive" },
  `${sections({ 总体结论: "通过" })}\n\n${table(
    "验收明细",
    ["任务编号", "状态"],
    [
      ["1", "通过"],
      ["2", "通过"],
      ["3", "通过"],
      ["3", "未验证"],
      ["99", "通过"]
    ]
  )}`
)
assert.equal(partialArchive.verdict, "incomplete")
assert.deepEqual(
  partialArchive.tasks.map(({ id, status }) => [id, status]),
  [
    ["1", "accepted"],
    ["2", "skipped"],
    ["3", "unverified"],
    ["4", "unverified"]
  ]
)
assert.throws(
  () =>
    readCouncilArtifact(
      {},
      { phase: "execution" },
      sections({ 执行日志: "任务尚未完成" })
    ),
  /交付物/
)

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
  /审核结论/
)
assert.throws(
  () =>
    readCouncilArtifact(
      {},
      reviewMessage,
      `审核说明\n${reviewJson.slice(0, -1)}`
    ),
  /审核结论/
)
assert.equal(
  readCouncilArtifact({}, reviewMessage, sections({ 审核结论: "通过" }))
    .verdict,
  "pass"
)
assert.equal(
  readCouncilArtifact({}, reviewMessage, "审核结论：通过。").verdict,
  "pass"
)
assert.equal(
  readCouncilArtifact({}, reviewMessage, "## **审核结论**：**退回修改**")
    .verdict,
  "revise"
)
assert.throws(
  () => readCouncilArtifact({}, reviewMessage, "```md\n审核结论：通过\n```"),
  /审核结论/
)
assert.throws(
  () =>
    readCouncilArtifact({}, reviewMessage, sections({ 审核理由: "待审核" })),
  /审核结论/
)
assert.throws(
  () =>
    readCouncilArtifact(
      {},
      reviewMessage,
      '审核说明\n```json\n{"reason":"待审核"}\n```\n补充说明'
    ),
  /审核结论/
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
  error: "必填产物不完整（缺少议题说明）",
  text: assignments("", recoveredTasks).trim()
}
restoreCouncilFraming(markdownSession, [
  { stage: "framing", answers: [markdownAnswer] }
])
assert.equal(markdownSession.stage, "memorial")
assert.equal(markdownAnswer.status, "done")
const memorialMessages = councilMessages(markdownSession)
assert.equal(memorialMessages.length, recoveredTasks.length)
assert.ok(
  memorialMessages.every(({ text }) =>
    text.includes(`<用户需求>\n${markdownSession.decree.issue}`)
  )
)

// 数字参考列应按回复中的显式对应关系解析，和在席官员的顺序无关。
const numberedSession = {
  ...oldSession,
  stage: "framing",
  members: councilRoles
    .slice(0, 5)
    .map(({ id }) => ({ role: id, provider: "chatgpt" })),
  artifacts: {},
  stageOutputs: {}
}
numberedSession.duties = assignDuties(numberedSession.members)
const numberedRows = [
  ["01（product 礼部尚书）", "05", "梳理需求", "需求清单"],
  ["02（engineering 工部尚书）", "01", "评估技术路线", "工程方案"],
  ["03（critic 侍中）", "02", "独立审核", "审核报告"],
  ["04（planner 尚书令）", "03", "拟定实施计划", "执行方案"],
  ["05（chair 中书令）", "04", "汇总方案", "最终提案"]
]
const numberedReply = (rows) =>
  `# 议题说明\n\n明确建设方案。\n\n${table(
    "任务分派",
    ["任务编号", "参考任务", "问题", "交付要求"],
    rows
  )}`
for (const changed of [
  ["03（critic 侍中）", "99", "独立审核", "审核报告"],
  ["03（critic 侍中）", "03", "独立审核", "审核报告"],
  ["02（critic 侍中）", "02", "独立审核", "审核报告"]
]) {
  const rows = numberedRows.slice()
  rows[2] = changed
  const result = readCouncilArtifact(
    numberedSession,
    { phase: "framing" },
    numberedReply(rows)
  )
  assert.equal(result.tasks[2].role, "critic")
  assert.equal(result.tasks[2].respondTo, "")
}
const numberedAnswer = {
  role: "chair",
  status: "error",
  error: "任务安排的发言官员或回应对象无效。",
  text: numberedReply(numberedRows)
}
restoreCouncilFraming(numberedSession, [
  { stage: "framing", answers: [numberedAnswer] }
])
assert.equal(numberedSession.stage, "memorial")
assert.equal(numberedAnswer.status, "done")
assert.deepEqual(
  numberedSession.artifacts.framing.chair.tasks.map(({ role, respondTo }) => [
    role,
    respondTo
  ]),
  [
    ["product", "chair"],
    ["engineering", "product"],
    ["critic", "engineering"],
    ["planner", "critic"],
    ["chair", "planner"]
  ]
)

oldSession.artifacts.framing.chair.document = "字".repeat(24000)
const longMessage = councilMessages(oldSession)[0].text
assert.equal(longMessage.length, 24000)
assert.ok(longMessage.endsWith("（节选，完整内容见议事记录）\n</议题说明>"))
console.log("政事堂回归通过：Markdown 阶段推进、旧回复恢复、议事顺序与授权门槛")
