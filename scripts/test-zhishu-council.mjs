import assert from "node:assert/strict"
import {
  advanceCouncil,
  assignDuties,
  councilMessages,
  councilRoles,
  councilSteps,
  readCouncilArtifact,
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
  const tasks = members.map((member, index) => ({
    role: member.role,
    respondTo: members[(index + 1) % count].role,
    question: "分析边界",
    output: "交付检查结果"
  }))
  assert.throws(
    () =>
      readCouncilArtifact(
        session,
        councilMessages(session)[0],
        JSON.stringify({
          brief: "需求",
          constraints: "范围",
          tasks: tasks.slice(1)
        })
      ),
    /覆盖所有/
  )
  const seen = ["decree"]
  const complete = (phase, dataFor) => {
    const messages = councilMessages(session)
    assert.ok(messages.length)
    assert.ok(messages.every((item) => item.phase === phase))
    for (const item of messages) {
      session.stageOutputs[item.role] = readCouncilArtifact(
        session,
        item,
        JSON.stringify(dataFor(item))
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
  complete("framing", () => ({ brief: "需求", constraints: "范围", tasks }))
  complete("memorial", (item) => ({
    position: "初步意见",
    evidence: "依据",
    uncertainty: "待确认",
    duties: coverage(item)
  }))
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
console.log("政事堂回归通过：3–9 人九项职能、统一十二环节、交叉复核与授权门槛")
