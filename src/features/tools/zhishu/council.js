// 官职使用稳定标识，模型、组合和议题各自保留自己的快照。
export const councilRoles = [
  {
    id: "chair",
    name: "宰相",
    duty: "主持讨论，分派辩论任务，综合结论",
    required: true
  },
  {
    id: "planner",
    name: "中书主议官",
    duty: "提出备选方案，写出实施步骤",
    required: true
  },
  {
    id: "critic",
    name: "谏议大夫",
    duty: "提出有依据的反对意见，核查逻辑与风险",
    required: true
  },
  {
    id: "auditor",
    name: "御史大夫",
    duty: "核查事实、来源和不确定性",
    required: false
  },
  {
    id: "specialist",
    name: "专业官员",
    duty: "分析议题中的专项问题并提出建议",
    required: false
  }
]

export const councilStages = {
  memorial: "独立奏议",
  assignment: "宰相分派",
  debate: "指定辩论",
  deliberation: "综合定议",
  review: "门下审核",
  approval: "等待裁决",
  approved: "已批准"
}

function parseModelJson(text) {
  const fenced = text.trim().match(/^```(?:json)?\s*([\s\S]*?)\s*```$/i)
  try {
    return JSON.parse(fenced?.[1] || text)
  } catch {
    throw new Error("模型没有返回要求的 JSON。请确认网页回答后重试本环节。")
  }
}

export function readAssignments(text, members) {
  const plan = parseModelJson(text)
  const roles = new Set(members.map((member) => member.role))
  if (
    !Array.isArray(plan?.tasks) ||
    plan.tasks.length < 2 ||
    plan.tasks.length >= roles.size
  ) {
    throw new Error("宰相必须为至少两名不同官员分派有效的辩论任务。")
  }
  const assigned = new Set()
  for (const task of plan.tasks) {
    if (
      !task ||
      !roles.has(task.role) ||
      task.role === "chair" ||
      assigned.has(task.role) ||
      !roles.has(task.respondTo) ||
      task.role === task.respondTo ||
      typeof task.question !== "string" ||
      !task.question.trim() ||
      task.question.length > 1600
    ) {
      throw new Error("辩论任务含有无效官职、回应对象或讨论问题。")
    }
    assigned.add(task.role)
  }
  if (!assigned.has("critic"))
    throw new Error("辩论必须包含谏议大夫的质疑任务。")
  return plan.tasks.map(({ role, respondTo, question }) => ({
    role,
    respondTo,
    question: question.trim()
  }))
}

export function readReview(text) {
  const result = parseModelJson(text)
  if (
    !["pass", "revise"].includes(result?.verdict) ||
    typeof result.reason !== "string" ||
    !result.reason.trim()
  ) {
    throw new Error("审核结果缺少通过、退回或审核理由。")
  }
  return { verdict: result.verdict, reason: result.reason.slice(0, 6000) }
}

function excerpt(text, limit) {
  return text.length > limit
    ? `${text.slice(0, limit)}\n（节选，原文见议事记录）`
    : text
}

export function memberName(role) {
  return councilRoles.find((item) => item.id === role)?.name || role
}

export function councilMessages(session) {
  const issue = `<议题>\n${excerpt(session.issue, 6000)}\n</议题>`
  const transcript = (record, limit) =>
    Object.entries(record || {})
      .map(
        ([role, text]) =>
          `${memberName(role)}（${role}）\n${excerpt(text, limit)}`
      )
      .join("\n\n")
  const chair = session.members.find((item) => item.role === "chair")
  const reviewer =
    session.members.find((item) => item.role === "auditor") ||
    session.members.find((item) => item.role === "critic")
  if (session.stage === "memorial") {
    return session.members.map((member) => {
      const role = councilRoles.find((item) => item.id === member.role)
      return {
        ...member,
        text: `你作为${role.name}独立奏议。职责是${role.duty}。只针对本次议题形成你的观点。列出依据、风险和待验证事项。\n\n${issue}`
      }
    })
  }
  if (session.stage === "assignment") {
    const roles = session.members
      .map((item) => `${item.role}（${memberName(item.role)}）`)
      .join("、")
    return [
      {
        ...chair,
        text: [
          "你是宰相。根据独立奏议为至少两名不同官员分别指定要回应的一位官员及一个具体问题。必须分派 critic，不派发给 chair。",
          `可用官职为 ${roles}。只输出 JSON，格式为 {"tasks":[{"role":"critic","respondTo":"planner","question":"需要讨论的问题"}]}。`,
          issue,
          `<独立奏议>\n${transcript(session.memorials, 2000)}\n</独立奏议>`
        ].join("\n\n")
      }
    ]
  }
  if (session.stage === "debate") {
    return session.tasks.map((task) => ({
      ...session.members.find((item) => item.role === task.role),
      text: `你是${memberName(task.role)}。以下是宰相分派的具体辩论任务。请给出论点、证据、异议和待核实事项。\n\n${issue}\n\n回应${memberName(task.respondTo)}：\n${excerpt(session.memorials[task.respondTo], 6000)}\n\n<讨论任务>\n${task.question}\n</讨论任务>`
    }))
  }
  if (session.stage === "deliberation") {
    return [
      {
        ...chair,
        text: [
          "你是宰相。请形成 Markdown《政事堂议决书》，包括议题、建议方案、备选方案、依据、风险、异议、不确定项和执行步骤。独立核实不了的内容请写明未验证。",
          issue,
          `<独立奏议>\n${transcript(session.memorials, 1300)}\n</独立奏议>`,
          `<指定辩论>\n${transcript(session.debates, 1400)}\n</指定辩论>`,
          session.review
            ? `<上次退回理由>\n${excerpt(session.review.reason, 2500)}\n</上次退回理由>`
            : ""
        ]
          .filter(Boolean)
          .join("\n\n")
      }
    ]
  }
  if (session.stage === "review") {
    return [
      {
        ...reviewer,
        text: `你是${memberName(reviewer.role)}，负责门下审核。核查议决书是否保留异议、说明证据、区分未验证信息，并提供可执行步骤。未经独立核实的事实应标记未验证。只输出 JSON，格式为 {"verdict":"pass或revise","reason":"具体审核理由"}。\n\n${issue}\n\n<议决书>\n${excerpt(session.decision, 14000)}\n</议决书>`
      }
    ]
  }
  return []
}
