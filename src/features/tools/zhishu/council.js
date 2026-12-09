import { parse, postprocess, preprocess } from "micromark"
import { gfm } from "micromark-extension-gfm"

// 官职标识用于已保存的组合，核心三席沿用已有标识。
export const councilRoles = [
  {
    id: "chair",
    name: "中书令（兼宰相）",
    duty: "主持提案",
    detail: "议事调度、方案制定、汇总与成文",
    required: true
  },
  {
    id: "critic",
    name: "侍中",
    duty: "质疑审核",
    detail: "事实核查、独立审核与封驳",
    required: true
  },
  {
    id: "planner",
    name: "尚书令",
    duty: "执行统筹",
    detail: "实施规划、任务统筹与验收",
    required: true
  },
  {
    id: "engineering",
    name: "工部尚书",
    duty: "技术工程",
    detail: "技术架构、工程实现与技术测试",
    deputy: "planner"
  },
  {
    id: "product",
    name: "礼部尚书",
    duty: "需求产品",
    detail: "需求分析、产品体验与规范",
    deputy: "chair"
  },
  {
    id: "resources",
    name: "户部尚书",
    duty: "成本资源",
    detail: "费用、工期、预算与资源",
    deputy: "planner"
  },
  {
    id: "risk",
    name: "兵部尚书",
    duty: "风险安全",
    detail: "战略、安全、风险与异常恢复",
    deputy: "critic"
  },
  {
    id: "compliance",
    name: "刑部尚书",
    duty: "法律合规",
    detail: "法律、隐私、版权与平台规则",
    deputy: "critic"
  },
  {
    id: "organization",
    name: "吏部尚书",
    duty: "组织分工",
    detail: "分工、职责、权限与交接",
    deputy: "planner"
  }
]

export const councilSteps = [
  ["decree", "皇帝下旨"],
  ["framing", "中书立题"],
  ["memorial", "独立奏议"],
  ["conference", "群臣会商"],
  ["factcheck", "事实核查"],
  ["deliberation", "综合定议"],
  ["review", "门下封驳"],
  ["planning", "尚书拟策"],
  ["decision", "议决成文"],
  ["approval", "皇帝裁决"],
  ["execution", "尚书执行"],
  ["archive", "复核归档"]
]
export const councilStages = {
  ...Object.fromEntries(councilSteps),
  assignment: "宰相分派",
  debate: "指定辩论",
  approved: "已批准",
  archived: "已归档"
}
export const councilVersion = 2
const rolesById = new Map(councilRoles.map((role) => [role.id, role]))

export function memberName(role, version = councilVersion) {
  if (version !== councilVersion) {
    return (
      {
        chair: "宰相",
        planner: "中书主议官",
        critic: "谏议大夫",
        auditor: "御史大夫",
        specialist: "专业官员"
      }[role] || role
    )
  }
  return rolesById.get(role)?.name || role
}

export function assignDuties(members) {
  const present = new Set(members.map((member) => member.role))
  return councilRoles.flatMap((role) => {
    const owner = present.has(role.id) ? role.id : role.deputy
    return present.has(owner)
      ? [{ id: role.id, name: role.duty, detail: role.detail, owner }]
      : []
  })
}

export function validCouncilRoster(members) {
  return (
    members.length >= 3 &&
    members.length <= councilRoles.length &&
    new Set(members.map((member) => member.role)).size === members.length &&
    members.every((member) => rolesById.has(member.role) && member.provider) &&
    assignDuties(members).length === councilRoles.length
  )
}

function excerpt(text, limit) {
  return text.length > limit
    ? `${text.slice(0, limit)}\n（节选，完整内容见议事记录）`
    : text
}

function summarize(value, limit) {
  return value ? excerpt(JSON.stringify(value), limit) : ""
}

const artifactFields = {
  memorial: ["position", "evidence", "uncertainty"],
  conference: ["arguments", "objections", "comparison"],
  factcheck: ["summary"],
  deliberation: [
    "proposal",
    "alternatives",
    "rationale",
    "disagreements",
    "limitations"
  ],
  reviewChecks: ["assessment", "mitigation"],
  review: ["reason"],
  planning: ["sequence", "resources"],
  decision: ["document", "limitations"],
  execution: ["delivery", "log", "limitations"],
  archive: ["acceptance", "openIssues"]
}

const dutyPhases = new Set(["memorial", "conference"])

const dutyTable = {
  key: "duties",
  title: "职能结论",
  columns: { id: "职能编号", status: "状态", finding: "结论" }
}

const markdownTables = {
  framing: {
    key: "tasks",
    title: "任务分派",
    columns: {
      role: "任务编号",
      respondTo: "参考任务",
      question: "问题",
      output: "交付要求"
    }
  },
  factcheck: {
    key: "facts",
    title: "事实核查",
    columns: {
      claim: "待核实事实",
      status: "状态",
      source: "证据摘录",
      note: "说明"
    }
  },
  planning: {
    key: "tasks",
    title: "实施任务",
    columns: {
      title: "任务",
      scope: "范围",
      acceptance: "验收标准",
      kind: "执行方式"
    }
  },
  archive: {
    key: "tasks",
    title: "验收明细",
    columns: { id: "任务编号", status: "状态", note: "说明" }
  }
}

const markdownValues = {
  verdict: {
    通过: "pass",
    退回修改: "revise",
    未完成: "incomplete"
  },
  status: {
    已处理: "addressed",
    不适用: "not_applicable",
    已验证: "verified",
    未验证: "unverified",
    通过: "accepted",
    已跳过: "skipped"
  },
  kind: {
    文本: "text",
    外部: "external"
  }
}

function councilMarkdownFormat(phase) {
  // 提示词与解析共用标题和列名，复用下面各阶段的校验规则。
  const sections = Object.fromEntries(
    (artifactFields[phase] || []).map((field) => [
      field,
      field === "document" ? "议决书" : artifactLabels[field]
    ])
  )
  if (phase === "review") sections.verdict = "审核结论"
  if (phase === "archive") sections.verdict = "总体结论"
  const table = dutyPhases.has(phase) ? dutyTable : markdownTables[phase]
  return { sections, table }
}

const instructions = {
  framing:
    "先写正文，梳理议题、目标、约束和待讨论的问题。再按执行顺序为每个任务编号安排一项工作，参考任务必须是另一个已列出的任务编号。",
  memorial:
    "独立给出观点和依据。逐项覆盖分配给你的职能，状态填「已处理」或「不适用」，并写清结论或不适用理由。",
  conference:
    "结合提供的前序意见回答讨论问题。逐项覆盖分配给你的职能，状态填「已处理」或「不适用」，并写清结论或不适用理由。",
  factcheck:
    "核查事实并给出结论。状态填「已验证」「未验证」或「不适用」。证据摘录只能使用用户提供的原文，没有可引用证据时填「未验证」，证据摘录留空。",
  deliberation: "保留争议及待核实事实，按取舍形成候选方案。",
  reviewChecks:
    "逐项交付分配给你的风险或合规复核任务，记录问题、适用条件和整改措施。交叉复核时核对同一事项的专项分析。",
  review:
    "独立审核候选方案，结合专项复核核对事实、风险、合规和异议。审核结论一栏只填「通过」或「退回修改」，在审核理由中指出具体问题。",
  planning:
    "列出实施路径、资源安排和 1～12 项任务。执行方式填「文本」（可以产出实际文本交付物）或「外部」（需使用外部工具或环境）。",
  decision:
    "写出完整议决书，包含方案、异议、证据、风险、审核意见、实施计划和验收标准。另列待验证事实、专业能力缺口及未解决风险。",
  execution:
    "只执行下列用户授权的文本任务，提供实际交付物、完成日志和限制。禁止声称已操作外部系统。",
  archive:
    "逐项对照批准时的任务范围、验收标准和实际交付物。总体结论一栏只填「通过」或「未完成」。验收明细的状态填「通过」「未验证」或「已跳过」。只有用户登记跳过的项目才可标记「已跳过」。"
}

export function councilMessages(session) {
  const { stage, members, decree, duties, artifacts, execution } = session
  const framing = artifacts.framing?.chair
  const tasks = framing?.tasks
  const issue = `<用户需求>\n${excerpt(decree.issue, 5000)}\n目标：${decree.goal || "用户未单独指定"}\n约束：${decree.constraints || "用户未另列"}\n</用户需求>`
  const make = (role, phase, inputs = []) => {
    const member = members.find((item) => item.role === role)
    const responsibility = duties.filter((item) => item.owner === role)
    const { sections, table } = councilMarkdownFormat(phase)
    const headings = Object.values(sections).map((title) => `## ${title}`)
    if (table) {
      const columns = Object.values(table.columns)
      headings.push(
        `## ${table.title}\n| ${columns.join(" | ")} |\n| ${columns.map(() => "---").join(" | ")} |`
      )
      if (table === dutyTable)
        headings.push(
          `职能编号必须各出现一次：${responsibility.map(({ id }) => id).join("、")}。`
        )
    }
    return {
      ...member,
      phase,
      text: [
        instructions[phase],
        `直接用 Markdown 回复。按下列标题填写正文，正文内的小标题用三级标题。${table ? "表格每项占一行，单元格内的竖线转义为 \\|。" : ""}\n\n${headings.join("\n\n")}`,
        issue,
        ...inputs,
        responsibility
          .map((item) => `${item.id} ${item.name}（${item.detail}）`)
          .join("\n")
      ]
        .filter(Boolean)
        .join("\n\n")
    }
  }
  if (stage === "framing") {
    // 分派回执依赖任务编号，网页提示词只提供每个编号的工作范围。
    const availableTasks = members.map(({ role }) => {
      const scope = duties.filter((item) => item.owner === role)
      return `${role}（${scope.map((item) => item.name).join("、")}）`
    })
    return [
      make("chair", stage, [
        `任务编号和工作范围\n${availableTasks.join("\n")}`,
        summarize(session.revisionNotes, 2000)
      ])
    ]
  }
  if (stage === "memorial") {
    const framingText = councilArtifactText({
      document: framing.document,
      brief: framing.brief,
      constraints: framing.constraints
    })
    return tasks.map((item) => {
      const message = make(item.role, stage, [
        summarize({ question: item.question, output: item.output }, 2400)
      ])
      if (!framingText) return message

      // 网页最多接收 24000 个字符，正文使用提示占用后的剩余空间。
      const start = "\n\n<议题说明>\n"
      const end = "\n</议题说明>"
      const available = 24000 - message.text.length - start.length - end.length
      const notice = "\n（节选，完整内容见议事记录）"
      const document =
        framingText.length > available
          ? framingText.slice(0, available - notice.length) + notice
          : framingText
      message.text += start + document + end
      return message
    })
  }
  if (stage === "conference")
    return tasks.map((item) =>
      make(item.role, stage, [
        summarize({ question: item.question, output: item.output }, 2400),
        summarize(artifacts.memorial[item.respondTo], 5400)
      ])
    )
  if (stage === "factcheck")
    return [make("critic", stage, [summarize(artifacts.conference, 12000)])]
  if (stage === "deliberation")
    return [
      make("chair", stage, [
        summarize(artifacts.conference, 9300),
        summarize(artifacts.factcheck, 3500),
        summarize(session.revisionNotes, 2200)
      ])
    ]
  if (stage === "review") {
    const proposal = summarize(artifacts.deliberation, 6000)
    if (artifacts.reviewChecks)
      return [
        make("critic", stage, [
          proposal,
          summarize(artifacts.factcheck, 3000),
          summarize(artifacts.reviewChecks, 6500)
        ])
      ]
    const owners = new Map()
    for (const id of ["risk", "compliance"]) {
      const duty = duties.find((item) => item.id === id)
      for (const role of duty.owner === "critic"
        ? ["critic", "planner"]
        : [duty.owner]) {
        const label =
          role === "planner" && duty.owner === "critic"
            ? `交叉复核${duty.name}`
            : `专项复核${duty.name}`
        owners.set(role, [...(owners.get(role) || []), label])
      }
    }
    return Array.from(owners, ([role, labels]) =>
      make(role, "reviewChecks", [
        labels.join("、"),
        proposal,
        summarize(artifacts.conference, 6000)
      ])
    )
  }
  if (stage === "planning")
    return [
      make("planner", stage, [
        summarize(artifacts.deliberation, 8500),
        summarize(artifacts.review, 4300)
      ])
    ]
  if (stage === "decision")
    return [
      make("chair", stage, [
        summarize(artifacts.deliberation, 4200),
        summarize(artifacts.factcheck, 2600),
        summarize(artifacts.review, 2000),
        summarize(artifacts.planning, 6500)
      ])
    ]
  if (
    stage === "execution" &&
    session.ruling?.verdict === "approved" &&
    execution.activeId
  ) {
    const authorized = session.ruling.tasks.find(
      (item) => item.id === execution.activeId && item.kind === "text"
    )
    if (
      authorized &&
      execution.authorized?.some((item) => item.id === authorized.id)
    )
      return [make("planner", stage, [summarize(authorized, 6500)])]
  }
  if (stage === "archive" && session.ruling?.verdict === "approved") {
    const responsible = new Set(["critic", "planner"])
    if (execution.results.some((item) => item.status === "delivered")) {
      responsible.add(duties.find((item) => item.id === "engineering").owner)
    }
    return Array.from(responsible, (role) =>
      make(role, stage, [
        summarize(session.ruling.tasks, 7200),
        summarize(execution.results, 9000)
      ])
    )
  }
  return []
}

export function restoreCouncilFraming(session, turns) {
  if (session.stage !== "framing") return
  // 旧记录和新记录都可用已保存的原文重新读取分派。
  const rejectedFormat =
    /^(必填产物不完整|任务安排|任务分派|回复缺少可读取的(?: JSON 产物|议事内容))/
  for (let index = turns.length - 1; index >= 0; index -= 1) {
    const turn = turns[index]
    if (turn.stage !== "framing") continue
    const answer = turn.answers.find(
      (item) =>
        item.role === "chair" &&
        item.text?.trim() &&
        item.status === "error" &&
        rejectedFormat.test(item.error)
    )
    if (!answer) continue
    try {
      const artifact = readCouncilArtifact(
        session,
        { phase: "framing" },
        answer.text
      )
      session.stageOutputs.chair = artifact
      advanceCouncil(session, "framing")
      answer.status = "done"
      answer.error = ""
      answer.document = councilArtifactText(artifact)
      return
    } catch {
      // 无法恢复分派时，仍保留原回复和原议事进度。
    }
  }
}

function findCouncilJson(raw) {
  // 跳过其他语言的代码块，从混排回复中找最后一份独立产物。
  const blocks =
    /^[ \t]*(`{3,}|~{3,})([^\r\n]*)\r?\n([\s\S]*?)(?:^[ \t]*\1[ \t]*(?=\r?$)|(?![\s\S]))|^[ \t]*\{/gm
  const tokens = /"(?:[^"\\]|\\[\s\S])*"|[{}]/g
  let payload
  for (let block; (block = blocks.exec(raw)); ) {
    const [, fence, language, content] = block
    let json = content
    if (fence) {
      const label = language.trim().toLowerCase()
      if (label ? label !== "json" : !json.trimStart().startsWith("{")) continue
    } else {
      const start = blocks.lastIndex - 1
      tokens.lastIndex = start + 1
      // 字符串里的花括号属于正文，不参与对象边界计算。
      let depth = 1
      for (let token; depth && (token = tokens.exec(raw)); ) {
        if (token[0] === "{") depth += 1
        if (token[0] === "}") depth -= 1
      }
      blocks.lastIndex = depth ? raw.length : tokens.lastIndex
      json = raw.slice(start, blocks.lastIndex)
    }
    payload = { json, start: block.index, end: blocks.lastIndex }
  }
  return payload
}

const councilMarkdownExtensions = [gfm()]
const nestedMarkdownBlocks = new Set([
  "blockQuote",
  "listOrdered",
  "listUnordered",
  "gfmFootnoteDefinition"
])

function plainCouncilLabel(value) {
  return value
    .trim()
    .replace(/^(`+|\*{1,2}|_{1,2})(.+)\1$/, "$2")
    .trim()
}

function readCouncilMarkdown(raw, phase) {
  const { sections, table } = councilMarkdownFormat(phase)
  const titles = new Map(
    Object.entries(sections).map(([key, title]) => [title, key])
  )
  if (table) titles.set(table.title, table.key)

  // 使用项目已有的 Markdown 和 GFM 解析器，保留正文源码并跳过代码块内的示例。
  const events = postprocess(
    parse({ extensions: councilMarkdownExtensions })
      .document()
      .write(preprocess()(raw, undefined, true))
  )
  const headings = []
  const rows = []
  let nested = 0
  let readingTable = false
  let row
  for (const [event, { type, start, end }] of events) {
    if (nestedMarkdownBlocks.has(type)) {
      nested += event === "enter" ? 1 : -1
      continue
    }
    if (nested) continue
    if (event === "exit") {
      if (type === "table") readingTable = false
      if (type === "tableRow") row = null
      continue
    }
    if (type === "atxHeading") {
      const title = plainCouncilLabel(
        raw.slice(start.offset, end.offset).replace(/^#+[ \t]+|[ \t]+#+$/g, "")
      ).replace(/[：:]$/, "")
      const key = titles.get(title)
      if (key) headings.push({ key, start: start.offset, end: end.offset })
    } else if (type === "table") {
      readingTable = table && headings.at(-1)?.key === table.key && !rows.length
    } else if (readingTable && type === "tableRow") {
      row = []
      rows.push(row)
    } else if (row && (type === "tableHeader" || type === "tableData")) {
      // 先保留空单元格，避免空的证据摘录导致后续列错位。
      row.push("")
    } else if (row && type === "tableContent") {
      row[row.length - 1] = raw
        .slice(start.offset, end.offset)
        .replace(/\\([\\|])/g, "$1")
    }
  }
  if (!headings.length) return null

  const data = {}
  for (const [index, { key, end }] of headings.entries()) {
    if (key === table?.key) continue
    const content = raw.slice(end, headings[index + 1]?.start).trim()
    if (key === "verdict") {
      const label = plainCouncilLabel(content)
      data[key] = markdownValues.verdict[label] ?? label
    } else {
      data[key] = content
    }
  }
  if (rows.length) {
    const [header, ...body] = rows
    const labels = header.map(plainCouncilLabel)
    const columns = Object.entries(table.columns).map(([key, title]) => [
      key,
      labels.indexOf(title)
    ])
    if (
      new Set(labels).size !== labels.length ||
      columns.some(([, index]) => index < 0) ||
      body.some((cells) => cells.length !== header.length)
    )
      throw new Error(`${table.title}表格缺少必填列，或有行的列数不完整。`)
    data[table.key] = body.map((cells) =>
      Object.fromEntries(
        columns.map(([key, index]) => {
          const content = cells[index]
          if (key === "status" || key === "kind") {
            const label = plainCouncilLabel(content)
            return [key, markdownValues[key][label] ?? label]
          }
          if (["id", "role", "respondTo"].includes(key))
            return [key, plainCouncilLabel(content)]
          return [key, content]
        })
      )
    )
  }
  if (phase === "framing")
    data.document = raw.slice(0, headings[0].start).trim()
  return data
}

export function readCouncilArtifact(session, message, text) {
  const phase = message.phase
  const raw = text.trim()
  const markdown = readCouncilMarkdown(raw, phase)
  let data = markdown
  let payload
  if (!data || (phase === "framing" && !data.tasks)) {
    // 保留旧式纯 JSON 和正文混排产物的读取方式。
    const fence = raw.match(/^```(?:json)?\s*([\s\S]*?)\s*```$/i)
    try {
      data = JSON.parse(fence?.[1] ?? raw)
    } catch {
      payload = findCouncilJson(raw)
      if (payload) {
        try {
          data = JSON.parse(payload.json)
        } catch {
          // 不从语法有误或未写完的对象中推断缺失字段。
        }
      }
    }
  }
  if (!data || typeof data !== "object" || Array.isArray(data))
    throw new Error("回复缺少可读取的议事内容，请按本阶段要求填写标题。")
  const valid = (value) => typeof value === "string" && Boolean(value.trim())
  const requiredText = (object, fields) => {
    const missing = fields.filter((key) => !valid(object?.[key]))
    if (missing.length) {
      const { sections, table } = councilMarkdownFormat(phase)
      const labels = missing.map(
        (key) => sections[key] || table?.columns[key] || artifactLabels[key]
      )
      throw new Error(`必填产物不完整（缺少${labels.join("、")}）`)
    }
    return Object.fromEntries(fields.map((key) => [key, object[key].trim()]))
  }
  if (phase === "framing") {
    const fromMarkdown = data === markdown
    let document = fromMarkdown ? markdown.document : ""
    if (payload && !fromMarkdown)
      document = [
        raw.slice(0, payload.start).trim(),
        raw.slice(payload.end).trim()
      ]
        .filter(Boolean)
        .join("\n\n")
    // 兼容旧回复把约束写成数组、把官员 ID 放在 speaker 的格式。
    const constraints = Array.isArray(data?.constraints)
      ? data.constraints
          .filter(valid)
          .map((value) => value.trim())
          .join("\n")
      : data?.constraints
    if (fromMarkdown && !document)
      throw new Error("必填产物不完整（缺少议题说明）")
    const artifact = document
      ? { document }
      : {
          ...requiredText(data, ["brief"]),
          constraints: typeof constraints === "string" ? constraints.trim() : ""
        }
    const roles = new Set(session.members.map((member) => member.role))
    if (!Array.isArray(data?.tasks) || data.tasks.length !== roles.size)
      throw new Error("任务安排必须逐一覆盖所有在席官员。")
    artifact.tasks = data.tasks.map((item) => {
      const role = roles.has(item?.role) ? item.role : item?.speaker
      if (
        !roles.has(role) ||
        !roles.has(item?.respondTo) ||
        role === item.respondTo
      )
        throw new Error("任务安排的发言官员或回应对象无效。")
      return {
        role,
        respondTo: item.respondTo,
        ...requiredText(item, ["question", "output"])
      }
    })
    if (new Set(artifact.tasks.map((item) => item.role)).size !== roles.size)
      throw new Error("任务安排必须逐一覆盖所有在席官员。")
    return artifact
  }
  const artifact = requiredText(data, artifactFields[phase])
  if (dutyPhases.has(phase)) {
    const expected = session.duties.filter(
      (item) => item.owner === message.role
    )
    const expectedIds = new Set(expected.map(({ id }) => id))
    const label = ({ id, name }) => (name ? `${id}（${name}）` : id)
    if (!Array.isArray(data.duties))
      throw new Error(
        `回复缺少职能结论，需覆盖 ${expected.map(label).join("、")}。`
      )

    const received = new Set()
    const duplicates = new Set()
    const unexpected = new Set()
    let missingId = false
    for (const item of data.duties) {
      const id = item?.id
      if (!valid(id)) {
        missingId = true
        continue
      }
      if (received.has(id)) duplicates.add(id)
      if (!expectedIds.has(id)) unexpected.add(id)
      received.add(id)
    }
    const missing = expected.filter(({ id }) => !received.has(id))
    const problems = [
      missing.length && `缺少 ${missing.map(label).join("、")}`,
      duplicates.size && `重复 ${[...duplicates].join("、")}`,
      unexpected.size && `未分配 ${[...unexpected].join("、")}`,
      missingId && "有职能结果缺少编号"
    ].filter(Boolean)
    if (problems.length)
      throw new Error(`职能结论有误，${problems.join("，")}。`)

    artifact.duties = data.duties.map((item) => {
      if (!["addressed", "not_applicable"].includes(item.status))
        throw new Error(`${item.id} 的状态须填写「已处理」或「不适用」。`)
      if (!valid(item.finding))
        throw new Error(`${item.id} 缺少结论或不适用理由。`)
      return {
        id: item.id,
        status: item.status,
        finding: item.finding.trim()
      }
    })
  }
  if (phase === "factcheck") {
    if (
      !Array.isArray(data.facts) ||
      !data.facts.length ||
      data.facts.length > 24
    )
      throw new Error("提交至少一条事实核查记录，或注明不适用及理由。")
    const supplied = Object.values(session.decree).filter(
      (item) => typeof item === "string"
    )
    artifact.facts = data.facts.map((item) => {
      const fields = requiredText(item, ["claim", "note"])
      if (!["verified", "unverified", "not_applicable"].includes(item.status))
        throw new Error("事实核查状态无效。")
      const source = typeof item.source === "string" ? item.source.trim() : ""
      const supported = source && supplied.some((text) => text.includes(source))
      return {
        ...fields,
        source,
        status:
          item.status === "verified" && !supported ? "unverified" : item.status
      }
    })
  }
  if (phase === "planning") {
    if (
      !Array.isArray(data.tasks) ||
      !data.tasks.length ||
      data.tasks.length > 12
    )
      throw new Error("实施计划需要 1～12 个有范围和验收标准的任务。")
    artifact.tasks = data.tasks.map((item, index) => {
      if (!["text", "external"].includes(item?.kind))
        throw new Error("实施任务的执行方式无效。")
      return {
        id: String(index + 1),
        kind: item.kind,
        ...requiredText(item, ["title", "scope", "acceptance"])
      }
    })
  }
  if (["review", "archive"].includes(phase)) {
    if (
      !(
        phase === "review" ? ["pass", "revise"] : ["pass", "incomplete"]
      ).includes(data.verdict)
    )
      throw new Error("缺少有效的审核或验收结论。")
    artifact.verdict = data.verdict
  }
  if (phase === "archive") {
    const results = new Map(
      session.execution.results.map((item) => [item.id, item])
    )
    if (
      !Array.isArray(data.tasks) ||
      data.tasks.length !== results.size ||
      new Set(data.tasks.map((item) => item?.id)).size !== results.size
    ) {
      throw new Error("验收报告必须逐项覆盖已登记的执行结果。")
    }
    artifact.tasks = data.tasks.map((item) => {
      const recorded = results.get(item?.id)
      if (
        !recorded ||
        !["accepted", "unverified", "skipped"].includes(item.status) ||
        (recorded.status === "skipped") !== (item.status === "skipped")
      ) {
        throw new Error("验收项编号或状态与实际执行记录不符。")
      }
      return {
        id: item.id,
        status: item.status,
        ...requiredText(item, ["note"])
      }
    })
    if (artifact.tasks.some((item) => item.status === "unverified"))
      artifact.verdict = "incomplete"
  }
  return artifact
}

const artifactLabels = {
  brief: "议题说明",
  constraints: "需求与约束",
  position: "初步观点",
  evidence: "依据",
  uncertainty: "待核实事项",
  arguments: "专业论证",
  objections: "质疑记录",
  comparison: "方案比较",
  summary: "核查结论",
  proposal: "候选方案",
  alternatives: "备选方案",
  rationale: "取舍依据",
  disagreements: "争议清单",
  limitations: "待核实与能力限制",
  assessment: "复核意见",
  mitigation: "应对措施",
  reason: "审核理由",
  sequence: "实施路径",
  resources: "资源安排",
  delivery: "交付物",
  log: "执行日志",
  acceptance: "验收结论",
  openIssues: "待处理事项"
}

export function councilArtifactText(artifact) {
  // 展示议事产物时使用中文字段名，原始回复仍作为议事记录保存。
  const sections = artifact.document ? [artifact.document] : []
  for (const [key, label] of Object.entries(artifactLabels)) {
    if (artifact[key]) sections.push(`**${label}**\n\n${artifact[key]}`)
  }
  if (artifact.duties)
    sections.push(
      `**职能结论**\n\n${artifact.duties
        .map(
          (item) =>
            `- ${rolesById.get(item.id).duty}${item.status === "not_applicable" ? "（不适用）" : ""} · ${item.finding}`
        )
        .join("\n")}`
    )
  if (artifact.facts)
    sections.push(
      `**事实核查**\n\n${artifact.facts
        .map((item) => {
          const status = {
            verified: "用户原文佐证",
            unverified: "未验证",
            not_applicable: "不适用"
          }[item.status]
          return `- ${item.claim}（${status}） · ${item.note}${item.source ? `\n\n  证据摘录 ${item.source}` : ""}`
        })
        .join("\n")}`
    )
  if (artifact.tasks)
    sections.push(
      `**任务清单**\n\n${artifact.tasks
        .map((item) => {
          if (item.role)
            return `- ${memberName(item.role)}回应${memberName(item.respondTo)} · ${item.question} · 产物 ${item.output}`
          if (item.title)
            return `- ${item.title} · ${item.scope} · 验收 ${item.acceptance}`
          const status = {
            accepted: "通过",
            unverified: "未验证",
            skipped: "已跳过"
          }[item.status]
          return `- 任务 ${item.id}（${status}） · ${item.note}`
        })
        .join("\n")}`
    )
  return sections.join("\n\n")
}

export function advanceCouncil(session, phase) {
  // 每个环节先完整提交产物，再推进状态。历轮原文由会话记录保留。
  session.artifacts[phase] = session.stageOutputs
  session.stageOutputs = {}
  if (phase === "reviewChecks") return
  if (
    phase === "review" &&
    session.artifacts.review.critic.verdict === "revise"
  )
    return
  if (phase === "execution") {
    const { activeId, results } = session.execution
    results.push({
      id: activeId,
      status: "delivered",
      ...session.artifacts.execution.planner
    })
    session.execution.activeId = null
    return
  }
  const index = councilSteps.findIndex(([id]) => id === phase)
  if (index >= 0) session.stage = councilSteps[index + 1]?.[0] || "archived"
}
