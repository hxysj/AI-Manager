const websites = {
  chatgpt: {
    url: "https://chatgpt.com/",
    hosts: ["chatgpt.com", "chat.openai.com"]
  },
  claude: { url: "https://claude.ai/new", hosts: ["claude.ai"] },
  gemini: {
    url: "https://gemini.google.com/app",
    hosts: ["gemini.google.com"]
  },
  grok: { url: "https://grok.com/", hosts: ["grok.com"] },
  deepseek: {
    url: "https://chat.deepseek.com/",
    hosts: ["chat.deepseek.com"],
    path: /^\/(?:a\/chat(?:\/s\/[^/]+)?\/?|sign_in\/?|sign_up\/?)?$/
  },
  doubao: {
    url: "https://www.doubao.com/chat",
    hosts: ["www.doubao.com"],
    path: /^\/chat(?:\/[^/]+)?\/?$/
  }
}
const providerIds = Object.keys(websites)
const maxReplyLength = 28000

function allowedUrl(provider, url) {
  try {
    const address = new URL(url)
    const website = websites[provider]
    return (
      address.protocol === "https:" &&
      !address.port &&
      website.hosts.includes(address.hostname) &&
      (!website.path || website.path.test(address.pathname))
    )
  } catch {
    return false
  }
}

function providerError(text) {
  const encoded = /^\[Error: i18n:(.+)\]$/s.exec(text)
  if (encoded) {
    try {
      const { key } = JSON.parse(encoded[1])
      const messages = {
        "error.draft_present": "网页里已有草稿，请处理草稿后重试",
        "error.existing_draft": "网页里已有草稿，请处理草稿后重试",
        "error.input_injection_failed":
          "网页编辑器中的内容与问题不一致，请检查网页草稿",
        "error.send_action_unavailable": "未找到此网页聊天框的发送按钮",
        "error.send_action_disabled": "网页发送按钮当前不可用",
        "error.send_unconfirmed": "网页未出现本次发送记录，请在浏览器核对",
        "error.response_in_progress": "此网页已有回答正在生成",
        "error.prompt_not_inserted": "网页编辑器未接收问题",
        "error.send_failed": "网页未确认发送，请先在浏览器核对",
        "error.not_ready": "网页会话尚未就绪，请在浏览器检查是否需要登录",
        "error.input_not_found": "无法找到网页输入框",
        "error.send_button_not_found": "无法找到网页发送按钮",
        "error.response_timeout": "等待网页回答超时，请在浏览器查看"
      }
      return messages[key] || "网页适配器未完成本次请求，请在浏览器查看会话"
    } catch {
      return "网页适配器未完成本次请求"
    }
  }
  return "网页适配器未完成本次请求，请在浏览器查看会话"
}

export function attachZhishuWeb(port) {
  const bindings = new Map()
  const scans = new Map()
  const pending = new Map()
  const starting = new Set()
  let closed = false

  function send(message) {
    if (!closed) port.postMessage(message)
  }

  async function sendToPage(binding, message) {
    return chrome.tabs.sendMessage(binding.tabId, message, {
      documentId: binding.documentId
    })
  }

  function finish(id, result) {
    const entry = pending.get(id)
    if (!entry) return
    clearTimeout(entry.timer)
    pending.delete(id)
    send({ type: "web-result", id, ...result })
  }

  function stopPage(id, entry) {
    void sendToPage(entry.binding, {
      action: "STOP_GENERATION",
      provider: entry.provider,
      workflowId: id,
      requestId: id
    }).catch(() => {})
  }

  function onPageMessage(message, sender) {
    if (
      !providerIds.includes(message?.provider) ||
      sender.frameId !== 0 ||
      !sender.documentId
    )
      return
    const { provider, requestId } = message
    if (!allowedUrl(provider, sender.url)) return
    const binding = bindings.get(sender.tab?.id)
    if (message.action === "STATUS_REPORT") {
      if (
        !binding ||
        binding.provider !== provider ||
        binding.documentId !== sender.documentId
      )
        return
      const authenticated = message.payload?.loggedIn
      binding.status =
        authenticated === true
          ? "ready"
          : authenticated === false
            ? "login-required"
            : "checking"
      binding.report?.()
      return
    }
    const entry = pending.get(requestId)
    if (
      !entry ||
      entry.provider !== provider ||
      message.workflowId !== requestId ||
      entry.binding.tabId !== sender.tab?.id ||
      entry.binding.documentId !== sender.documentId
    )
      return
    if (
      message.action !== "RESPONSE_CHUNK" &&
      message.action !== "RESPONSE_DONE"
    )
      return
    if (typeof message.payload !== "string") return
    const text = message.payload.slice(0, maxReplyLength)
    const truncated = text.length < message.payload.length
    if (message.action === "RESPONSE_CHUNK") {
      send({ type: "web-progress", id: requestId, data: { text, truncated } })
    } else if (text.startsWith("[Error:")) {
      finish(requestId, { error: providerError(text) })
    } else if (text.trim()) {
      finish(requestId, {
        data: { text, truncated, pathname: new URL(sender.url).pathname }
      })
    } else {
      finish(requestId, { error: "网页已结束生成，适配器没有读到回答" })
    }
  }

  function onTabGone(tabId) {
    bindings.delete(tabId)
    for (const [id, entry] of pending) {
      if (entry.binding.tabId === tabId)
        finish(id, { error: "标签页已关闭或重新加载，请先核对网页会话" })
    }
  }

  function onTabUpdated(tabId, changes) {
    if (changes.status === "loading") onTabGone(tabId)
  }

  chrome.runtime.onMessage.addListener(onPageMessage)
  chrome.tabs.onRemoved.addListener(onTabGone)
  chrome.tabs.onUpdated.addListener(onTabUpdated)

  async function probe(provider, tab) {
    if (tab.status !== "complete" || tab.discarded)
      return { provider, tabId: tab.id, status: "checking" }
    const target = { tabId: tab.id, frameIds: [0] }
    const [frame] = await chrome.scripting.executeScript({
      target,
      func: () => location.href
    })
    if (!frame?.documentId || !allowedUrl(provider, frame.result))
      return { provider, tabId: tab.id, status: "checking" }
    const binding = {
      provider,
      tabId: tab.id,
      documentId: frame.documentId,
      status: "checking"
    }
    bindings.set(tab.id, binding)
    let timer
    const reported = new Promise((resolve) => {
      binding.report = resolve
      timer = setTimeout(resolve, 900)
    })
    try {
      const message = { action: "CHECK_STATUS", provider }
      const result = await sendToPage(binding, message).catch(() => null)
      if (!result?.ok) {
        await chrome.scripting.executeScript({
          target: { tabId: tab.id, documentIds: [frame.documentId] },
          files: [`zhishu-adapters/${provider}.js`]
        })
        await sendToPage(binding, message)
      }
      await reported
      return {
        provider,
        status: binding.status,
        tabId: tab.id,
        documentId: binding.documentId,
        pathname: new URL(frame.result).pathname
      }
    } finally {
      clearTimeout(timer)
      delete binding.report
    }
  }

  function check(provider, tab) {
    if (!scans.has(tab.id)) {
      scans.set(
        tab.id,
        probe(provider, tab)
          .catch(() => ({ provider, tabId: tab.id, status: "unavailable" }))
          .finally(() => scans.delete(tab.id))
      )
    }
    return scans.get(tab.id)
  }

  async function execute({ id, method, params }) {
    if (method === "web-status") {
      // 只检测桌面端所选组织里的站点，优先保留已绑定的席位。
      const scope = Array.isArray(params?.members)
        ? params.members.slice(0, providerIds.length)
        : []
      const allowed = scope.filter((member) =>
        providerIds.includes(member?.provider)
      )
      if (!allowed.length) return []
      const tabs = await chrome.tabs.query({})
      const used = new Set()
      const assigned = allowed.map((member) => {
        const tab = tabs.find(
          (item) =>
            item.id === member.tabId &&
            allowedUrl(member.provider, item.url) &&
            !used.has(item.id)
        )
        if (tab) used.add(tab.id)
        return { member, tab }
      })
      const ordered = tabs.sort(
        (a, b) =>
          Number(b.active) - Number(a.active) ||
          (b.lastAccessed || 0) - (a.lastAccessed || 0)
      )
      return Promise.all(
        assigned.map(async ({ member, tab }) => {
          if (!tab && !member.tabId) {
            tab = ordered.find(
              (item) =>
                !used.has(item.id) && allowedUrl(member.provider, item.url)
            )
            if (tab) used.add(tab.id)
          }
          const state = tab
            ? await check(member.provider, tab)
            : { provider: member.provider, status: "closed" }
          return { ...state, memberId: member.id }
        })
      )
    }
    const provider = params?.provider
    if (method === "web-stop") {
      const waiting = starting.delete(params?.requestId)
      if (waiting)
        send({
          type: "web-result",
          id: params.requestId,
          error: "已取消发往网页的问题"
        })
      const entry = pending.get(params?.requestId)
      if (entry) {
        stopPage(params.requestId, entry)
        finish(params.requestId, {
          error: "已从智枢停止等待，请在浏览器核对生成状态"
        })
      }
      return { stopped: waiting || Boolean(entry) }
    }
    if (!providerIds.includes(provider)) throw new Error("未知网页模型")
    if (method === "web-open") {
      const tabs = await chrome.tabs.query({})
      const excluded = new Set(
        Array.isArray(params.excludeTabIds)
          ? params.excludeTabIds.slice(0, providerIds.length)
          : []
      )
      const tab =
        tabs.find(
          (item) => item.id === params.tabId && allowedUrl(provider, item.url)
        ) ||
        (!params.tabId &&
          tabs.find(
            (item) => !excluded.has(item.id) && allowedUrl(provider, item.url)
          ))
      if (tab) {
        await chrome.windows.update(tab.windowId, { focused: true })
        await chrome.tabs.update(tab.id, { active: true })
        return { tabId: tab.id }
      }
      const created = await chrome.tabs.create({ url: websites[provider].url })
      return { tabId: created.id }
    }
    if (method !== "web-send") throw new Error("未知智枢操作")
    const text = typeof params.text === "string" ? params.text : ""
    if (!text.trim() || text.length > 24000)
      throw new Error("问题为空或超过 24000 字")
    starting.add(id)
    const tab = await chrome.tabs.get(params.tabId).catch(() => null)
    const state =
      tab && allowedUrl(provider, tab.url) ? await check(provider, tab) : null
    if (!starting.delete(id)) return
    if (closed || state?.status !== "ready") throw new Error("网页会话尚未就绪")
    const binding = bindings.get(tab.id)
    if (
      !binding ||
      binding.documentId !== state.documentId ||
      binding.documentId !== params.documentId ||
      binding.tabId !== params.tabId ||
      state.pathname !== params.pathname
    )
      throw new Error("网页会话已切换，请刷新连接后重新选择")
    if (
      [...pending.values()].some(
        (entry) => entry.binding.tabId === binding.tabId
      )
    )
      throw new Error("这个网页正在回答另一条问题")
    const timer = setTimeout(() => {
      const entry = pending.get(id)
      if (entry) stopPage(id, entry)
      finish(id, { error: "等待网页回答超时，请在浏览器核对是否已发送" })
    }, 600000)
    pending.set(id, { provider, binding, timer })
    try {
      if (provider === "gemini")
        await chrome.tabs.update(binding.tabId, { active: true })
      if (!pending.has(id)) return
      const ack = await sendToPage(binding, {
        action: "SEND_MESSAGE",
        provider,
        workflowId: id,
        requestId: id,
        payload: { text }
      })
      if (!ack?.ok && !ack?.failureAlreadyReported) {
        finish(id, { error: "网页未确认受理，请在浏览器核对本次消息" })
      }
    } catch {
      finish(id, { error: "无法确认网页是否受理，请在浏览器核对本次消息" })
    }
  }

  return {
    handle(message) {
      void execute(message)
        .then((data) => {
          if (message.method !== "web-send")
            send({ type: "web-result", id: message.id, data })
        })
        .catch((error) =>
          send({
            type: "web-result",
            id: message.id,
            error: String(error.message || error)
          })
        )
    },
    close() {
      closed = true
      chrome.runtime.onMessage.removeListener(onPageMessage)
      chrome.tabs.onRemoved.removeListener(onTabGone)
      chrome.tabs.onUpdated.removeListener(onTabUpdated)
      for (const [id, entry] of pending) {
        clearTimeout(entry.timer)
        stopPage(id, entry)
      }
      pending.clear()
      starting.clear()
    }
  }
}
