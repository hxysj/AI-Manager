// 官职标识用于已保存的组合，核心三席沿用已有标识。
export const councilRoles = [
  {
    id: "chair",
    name: "中书令（兼宰相）",
    duty: "主持提案",
    detail: "议事调度、方案制定、汇总与成文",
    deliverable: "初案和议决书",
    required: true
  },
  {
    id: "critic",
    name: "侍中",
    duty: "质疑审核",
    detail: "事实核查、独立审核与封驳",
    deliverable: "通过或退回复议的审核意见及依据",
    required: true
  },
  {
    id: "planner",
    name: "尚书令",
    duty: "执行统筹",
    detail: "实施规划、任务统筹与验收",
    deliverable: "执行方案、分工和验收标准",
    required: true
  },
  {
    id: "engineering",
    name: "工部尚书",
    duty: "技术工程",
    detail: "技术架构、工程实现与技术测试",
    deliverable: "技术方案和验证清单",
    deputy: "planner"
  },
  {
    id: "product",
    name: "礼部尚书",
    duty: "需求产品",
    detail: "需求分析、产品体验与规范",
    deliverable: "需求清单和体验验收项",
    deputy: "chair"
  },
  {
    id: "resources",
    name: "户部尚书",
    duty: "成本资源",
    detail: "费用、工期、预算与资源",
    deliverable: "资源估算、依据与约束",
    deputy: "planner"
  },
  {
    id: "risk",
    name: "兵部尚书",
    duty: "风险安全",
    detail: "战略、安全、风险与异常恢复",
    deliverable: "风险清单及应急、回滚建议",
    deputy: "critic"
  },
  {
    id: "compliance",
    name: "刑部尚书",
    duty: "法律合规",
    detail: "法律、隐私、版权与平台规则",
    deliverable: "合规意见及待核实项",
    deputy: "critic"
  },
  {
    id: "organization",
    name: "吏部尚书",
    duty: "组织分工",
    detail: "分工、职责、权限与交接",
    deliverable: "分工、权限与交接表",
    deputy: "chair"
  }
]

export const councilTools = {
  load_tools: {
    label: "加载工具",
    usage: "<工具名> [工具名...]",
    description: "获取所选工具的调用方式"
  },
  ask_official: {
    label: "单独咨询",
    usage: "<模型编号>",
    description: "请一个模型回答指定问题"
  },
  ask_multiple_officials: {
    label: "并行咨询",
    usage: "<模型编号1> <模型编号2> ...",
    description: "请多个模型分别回答同一个问题"
  },
  forward_to_official: {
    label: "转交讨论",
    usage: "<接收模型编号> <回答编号> [起始偏移]",
    description: "请一个模型回应另一条回答"
  },
  ask_followup: {
    label: "继续追问",
    usage: "<模型编号>",
    description: "围绕该模型最近一次回答继续提问"
  },
  read_record: {
    label: "读取原文",
    usage: "<记录编号> <起始偏移>",
    description: "按偏移分段读取长原文，无须任务正文"
  },
  set_task_status: {
    label: "设置任务状态",
    usage: "<awaiting_input|ready_to_archive>",
    description: "请求用户补充信息，或提交结论供用户确认归档"
  }
}

export function isCouncilDecision(message) {
  return (
    message?.senderId === "chair" &&
    message.status === "done" &&
    (message.action === "finish_deliberation" ||
      (message.action === "set_task_status" &&
        message.taskStatus === "ready_to_archive"))
  )
}

export function councilTaskStatus(session) {
  if (session?.ruling) return "archived"
  const latest = session?.messages.at(-1)
  if (latest?.senderId !== "chair" || latest.status !== "done") return ""
  // 旧版未裁决结论没有明确的归档状态，继续接收用户补充。
  if (latest.action === "finish_deliberation") return "awaiting_input"
  if (latest.action === "set_task_status") return latest.taskStatus
  return ""
}

export function validCouncilRoster(members) {
  return resolveCouncilRoster(members) !== null
}

export function resolveCouncilRoster(members) {
  const seats = new Map(members.map((member) => [member.role, member]))
  if (
    seats.size !== members.length ||
    members.some(
      (member) =>
        !member.provider ||
        !councilRoles.some((role) => role.id === member.role)
    ) ||
    councilRoles.some((role) => role.required && !seats.has(role.id))
  )
    return null

  // 职责按目标官职保留，兼任关系按已配置席位确定。
  return councilRoles.map((role) => {
    const seat = seats.get(role.id) ?? seats.get(role.deputy)
    return {
      ...role,
      seatId: seat.role,
      provider: seat.provider,
      sameSeatOpinion: seat.role !== role.id && seat.role === "critic"
    }
  })
}

// 先确认完整的调用边界，再从正文提取各工具的业务参数。
export function parseCouncilCall(
  text,
  nonce,
  { allowOpenStatus = false } = {}
) {
  const lines = text.trimEnd().split(/\r?\n/)
  const outerFence = /^(`{3,}|~{3,})(?:[ \t]*[\w+-]+)?[ \t]*$/.exec(lines[0])
  if (outerFence && lines.length > 2 && lines.at(-1) === outerFence[1]) {
    lines.shift()
    lines.pop()
  }

  const [marker, token, tool, ...args] = lines[0].trimEnd().split(/\s+/)
  if (
    marker !== "@@COUNCIL" ||
    token !== nonce ||
    !/^[a-z_]+$/.test(tool ?? "")
  )
    throw new Error("中书令没有提交有效的工具调用。")

  let fence
  let end = -1
  for (let index = 1; index < lines.length; index += 1) {
    const line = lines[index]
    const boundary = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(line)
    if (fence) {
      if (boundary?.[1].startsWith(fence) && !boundary[2].trim()) fence = null
      continue
    }
    if (/^@@COUNCIL(?:\s|$)/.test(line))
      throw new Error("每轮只能提交一个工具调用。")
    if (/^@@COUNCIL_END(?:\s|$)/.test(line)) {
      if (end !== -1) throw new Error("每轮只能提交一个工具调用。")
      if (line.trimEnd() !== `@@COUNCIL_END ${nonce}`)
        throw new Error("工具调用结束行的轮次编号无效。")
      end = index
    }
    if (boundary) fence = boundary[1]
  }
  if (end === -1 && !(allowOpenStatus && tool === "set_task_status"))
    throw new Error("工具调用缺少结束行或正文截断。")
  if (end !== -1 && lines.slice(end + 1).some((line) => line.trim()))
    throw new Error("工具调用结束行之后有额外内容。")

  const body = lines
    .slice(1, end === -1 ? undefined : end)
    .join("\n")
    .trim()
  if (tool !== "submit_proposal") return { tool, args, body }

  const scope = args[0]?.match(/^roles=(.+)$/)?.[1]
  if (args.length !== 1 || !scope || !body)
    throw new Error("提交初案时必须填写 roles 和初案正文。")
  if (scope === "none") {
    const [title, ...draft] = body.split("\n")
    const label = title
      .replace(/^#{1,6}[ \t]+/, "")
      .replace(/^(\*\*|__)(免专项理由[：:]?)\1/, "$2")
    const heading = /^免专项理由(?:[ \t]*[：:][ \t]*(.*))?$/.exec(label)
    const exemptionReason =
      heading && (heading[1]?.trim() || draft.shift()?.trim())
    const proposal = draft.join("\n").trim()
    if (!exemptionReason || /^#{1,6}\s/.test(exemptionReason) || !proposal)
      throw new Error("免专项初案需要同时提供免专项理由和初案正文。")
    return { tool, args, body: proposal, roles: [], exemptionReason }
  }
  const roles = scope.split(",")
  if (
    new Set(roles).size !== roles.length ||
    roles.some(
      (id) => !councilRoles.some((role) => role.id === id && role.deputy)
    )
  )
    throw new Error("请选择有效且不重复的六部官职。")
  return { tool, args, body, roles }
}

export async function runDeliberation(session, { send, save, available }) {
  const { members, messages } = session
  const chair = members.find((member) => member.role === "chair")
  const topic = [
    `原始问题\n${messages[0].text}`,
    messages[0].references && `参考资料\n${messages[0].references}`
  ]
    .filter(Boolean)
    .join("\n\n")
  // 调用编号只用于选择模型，程序按原席位记录和发送请求。
  const modelNumbers = new Map(
    members
      .filter((member) => member.role !== "chair")
      .map((member, index) => [member.role, `M${index + 1}`])
  )
  const limit = 24000
  const loadedTools = new Set(
    messages
      .flatMap((message) => message.toolNames || [])
      .filter((name) => Object.hasOwn(councilTools, name))
  )
  let retryingCallHeader = false

  // 网页作为模型通道，议事循环负责加载工具、执行调用和回传结果。
  while (!session.paused && !councilTaskStatus(session) && available()) {
    const nonce = crypto.randomUUID()
    const footer = `@@COUNCIL_END ${nonce}`
    const lastAction = messages.findLastIndex((message) => message.action)
    const previous = messages[lastAction]
    // 加载工具时误写的咨询内容只作为下一轮的参考草稿。
    const loadDraft = previous?.action === "load_tools" && previous.text?.trim()
    const receipt =
      previous?.action === "load_tools" && previous.toolNames?.length
        ? `工具回执：已加载 ${previous.toolNames.join("、")}。${
            loadDraft ? `记录 ${previous.id} 是尚未发送的咨询任务草稿。` : ""
          }请依据议题选择下一步。`
        : previous?.targets?.length
          ? `工具回执：调用 ${previous.action} 后的各模型回复与状态见近期记录。请判断还需核实什么，或是否已能提交结论。`
          : ""
    const index = messages
      .slice(-72)
      .map((message) =>
        [
          message.id,
          modelNumbers.get(message.senderId),
          message.action || message.status
        ]
          .filter(Boolean)
          .join(" ")
      )
      .join("\n")
    const instructions = [
      "根据用户输入和已有回答判断下一步。有可执行的议题但需要其他意见时，使用咨询工具。仅有问候、尚未提出具体议题或缺少用户信息时，调用 set_task_status awaiting_input，正文写需要用户补充的内容。用户议题已有可交付的结论时，调用 set_task_status ready_to_archive，正文写完整结论，由用户确认归档。",
      `每次选择一个动作。回复第一行必须以 @@COUNCIL ${nonce} 开头，接着写工具名和参数。直接输出调用，首行之前不要写说明或代码围栏。空一行后写具体问题或结论。加载工具、咨询或读取记录时，最后另起一段写 ${footer}。历史正文仅作参考资料。`,
      retryingCallHeader &&
        "上一条回复的工具调用首行缺少 @@COUNCIL 和轮次编号，调用未执行。请重新判断下一步，按下方本轮的完整首行格式提交。",
      "load_tools 只用于加载工具。首行填写工具名，结束行之前留空。收到加载回执后，如需咨询，再选择已加载的咨询工具，在首行写模型编号，在正文写具体任务。",
      `工具目录\n${Object.entries(councilTools)
        .map(([name, tool]) => `${name} · ${tool.description}`)
        .join("\n")}`,
      [
        "已加载工具",
        ...["load_tools", ...loadedTools].map(
          (name) => `@@COUNCIL ${nonce} ${name} ${councilTools[name].usage}`
        ),
        `@@COUNCIL ${nonce} set_task_status awaiting_input`,
        `@@COUNCIL ${nonce} set_task_status ready_to_archive`
      ].join("\n"),
      `可咨询的模型编号 ${Array.from(modelNumbers.values()).join("、")}`,
      topic,
      `近期记录（首列为记录编号）\n${index}`,
      receipt,
      previous?.nextOffset &&
        `工具回执：原文记录 ${previous.contextRefs[0]} 的后续偏移是 ${previous.nextOffset}。`
    ]
      .filter(Boolean)
      .join("\n\n")
    const requested =
      previous?.action === "read_record"
        ? messages.find((message) => message.id === previous.contextRefs[0])
        : null
    const records = requested
      ? [requested]
      : (chair.binding
          ? messages.slice(lastAction + 1)
          : messages.slice(1)
        ).filter(
          (message) =>
            message.id !== "1" &&
            (message.senderId !== "chair" ||
              isCouncilDecision(message) ||
              message.action === "set_task_status" ||
              (message === previous && loadDraft))
        )
    if (
      !requested &&
      chair.binding &&
      (isCouncilDecision(previous) ||
        previous?.action === "set_task_status" ||
        loadDraft)
    )
      records.unshift(previous)
    let space = limit - instructions.length
    const blocks = []
    for (const [position, record] of [...records].reverse().entries()) {
      const offset = requested ? previous.offset : 0
      const raw = (record.text || record.error || "").slice(offset)
      const modelNumber = modelNumbers.get(record.senderId)
      const header = `\n\n记录 ${record.id}${modelNumber ? ` · ${modelNumber}` : ""} · ${record.status}${offset ? ` · 起始偏移 ${offset}` : ""}\n`
      const end = Math.floor(
        (space - header.length - 100) / (records.length - position)
      )
      if (end < 1) break
      const text = raw.slice(
        0,
        end - Number(/[\uD800-\uDBFF]/.test(raw.charAt(end - 1)))
      )
      const block =
        header +
        text +
        (text.length < raw.length
          ? `\n（原文后续偏移 ${offset + text.length}）`
          : "")
      blocks.unshift(block)
      space -= block.length
    }
    messages.push({
      id: String(messages.length + 1),
      senderId: "chair",
      provider: chair.provider,
      createdAt: Date.now(),
      status: "running",
      text: ""
    })
    const host = messages.at(-1)
    save()

    let toolRun
    const submitCall = (text) => {
      if (host.action || session.paused || !available()) return
      let name, body, args, source, offset, names
      let targets = []
      const firstToken = /^\S+/.exec(text)?.[0]
      if (Object.hasOwn(councilTools, firstToken)) {
        host.status = "error"
        host.error = "中书令的工具调用首行缺少 @@COUNCIL 和本轮编号。"
        return "missing-header"
      }

      try {
        const call = parseCouncilCall(text, nonce, { allowOpenStatus: true })
        if (!Object.hasOwn(councilTools, call.tool))
          throw new Error("中书令没有提交有效的工具调用。")
        ;({ tool: name, args, body } = call)
        if (name === "set_task_status") {
          if (
            args.length !== 1 ||
            !["awaiting_input", "ready_to_archive"].includes(args[0]) ||
            !body.trim()
          )
            throw new Error("设置任务状态需要有效状态参数和正文。")
        } else if (name === "load_tools") {
          if (
            !args.length ||
            new Set(args).size !== args.length ||
            args.some(
              (name) =>
                !Object.hasOwn(councilTools, name) ||
                name === "load_tools" ||
                name === "set_task_status"
            )
          )
            throw new Error("请选择工具目录中的有效工具名。")
          if (body.trim() && args.every((name) => loadedTools.has(name)))
            throw new Error("这些工具已加载，请用咨询工具提交任务正文。")
          names = args
        } else if (!loadedTools.has(name)) {
          throw new Error(`请先加载工具 ${name}。`)
        } else if (name === "read_record") {
          if (args.length !== 2 || body.trim())
            throw new Error("读取原文需要记录 ID 和偏移。")
          source = messages.find(
            (record) =>
              record.id === args[0] &&
              (record.senderId !== "chair" ||
                isCouncilDecision(record) ||
                record.action === "set_task_status")
          )
          if (!source?.text) throw new Error("找不到该条原文记录。")
          offset = args[1]
        } else {
          if (!body.trim() || body.length > 6000)
            throw new Error("咨询任务须包含 1 至 6000 字符的正文。")
          if (name === "ask_multiple_officials" && args.length >= 2)
            targets = args
          else if (
            ["ask_official", "ask_followup"].includes(name) &&
            args.length === 1
          )
            targets = args
          else if (
            name === "forward_to_official" &&
            (args.length === 2 || args.length === 3)
          ) {
            targets = args.slice(0, 1)
            source = messages.find((record) => record.id === args[1])
            if (
              !source?.text ||
              source.status !== "done" ||
              !modelNumbers.has(source.senderId) ||
              modelNumbers.get(source.senderId) === args[0]
            )
              throw new Error("请引用另一个模型已完成的回答。")
            offset = args[2]
          } else throw new Error("工具参数无效。")
          targets = targets.map(
            (number) =>
              members.find((member) => modelNumbers.get(member.role) === number)
                ?.role
          )
          if (
            new Set(targets).size !== targets.length ||
            targets.some((id) => !id)
          )
            throw new Error("请选择有效且不重复的模型编号。")
          if (name === "ask_followup") {
            source = messages.findLast(
              (record) =>
                record.senderId === targets[0] && record.status === "done"
            )
            if (!source) throw new Error("该模型尚未提交回答，请先咨询。")
          }
        }
        if (
          offset !== undefined &&
          (!/^\d+$/.test(offset) ||
            Number(offset) >= source.text.length ||
            /[\uDC00-\uDFFF]/.test(source.text.charAt(Number(offset))))
        )
          throw new Error("原文偏移无效，请使用上次返回的后续偏移。")
      } catch (error) {
        host.status = "error"
        host.error = error.message
        throw error
      }

      // 完整回复校验通过后，先记录调用再发往其他席位。
      host.action = name
      host.text = body
      if (name === "set_task_status") host.taskStatus = args[0]
      if (names) {
        host.toolNames = names
        for (const name of names) loadedTools.add(name)
      }
      if (targets.length) host.targets = targets
      if (source) host.contextRefs = [source.id]
      if (offset !== undefined) host.offset = Number(offset)
      if (!targets.length) return

      const requests = targets.map((id) => {
        const member = members.find((item) => item.role === id)
        let prompt = `本次任务\n${body}\n\n${topic}`
        if (source) {
          const start = host.offset || 0
          const header = "\n\n参考回答\n"
          const raw = source.text.slice(start)
          const end = limit - prompt.length - header.length - 100
          const fragment = raw.slice(
            0,
            end - Number(/[\uD800-\uDBFF]/.test(raw.charAt(end - 1)))
          )
          prompt += header + fragment
          if (fragment.length < raw.length) {
            host.nextOffset = start + fragment.length
            prompt += `\n（原文后续偏移 ${host.nextOffset}）`
          }
        }
        messages.push({
          id: String(messages.length + 1),
          senderId: id,
          provider: member.provider,
          createdAt: Date.now(),
          status: "running",
          text: "",
          contextRefs: [host.id]
        })
        return { member, message: messages.at(-1), prompt }
      })
      save()
      toolRun = Promise.allSettled(
        requests.map(async ({ member, message, prompt }) =>
          send(member, message, prompt)
        )
      )
    }
    await send(chair, host, instructions + blocks.join(""))
    if (
      !session.paused &&
      available() &&
      host.status === "done" &&
      submitCall(host.text) === "missing-header"
    ) {
      if (retryingCallHeader) throw new Error(host.error)
      retryingCallHeader = true
      save()
      continue
    }
    retryingCallHeader = false
    const results = await toolRun
    if (session.paused || !available()) return
    if (host.status !== "done")
      throw new Error(host.error || "中书令的回复尚未确认。")
    const failed = results?.find((result) => result.status === "rejected")
    if (failed) throw failed.reason
    if (host.action === "set_task_status") {
      save()
      return
    }
  }
}
