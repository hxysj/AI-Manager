const websites = {
  chatgpt: {
    url: "https://chatgpt.com/",
    hosts: ["chatgpt.com", "chat.openai.com"],
    conversationPath: /^\/c\/([\w-]+)\/?$/
  },
  claude: { url: "https://claude.ai/new", hosts: ["claude.ai"] },
  gemini: {
    url: "https://gemini.google.com/app",
    hosts: ["gemini.google.com"],
    newPath: /^\/(?:u\/\d+\/)?app\/?$/,
    conversationPath: /^\/(?:u\/\d+\/)?app\/([\w-]+)\/?$/
  },
  grok: {
    url: "https://grok.com/",
    hosts: ["grok.com"],
    newPath: /^\/(?:chat\/?)?$/,
    conversationPath: /^\/c\/([\w-]+)\/?$/,
    preserveUnconfirmedResponse: true
  },
  deepseek: {
    url: "https://chat.deepseek.com/",
    hosts: ["chat.deepseek.com"],
    path: /^\/(?:a\/chat(?:\/s\/[^/]+)?\/?|sign_in\/?|sign_up\/?)?$/,
    newPath: /^\/(?:a\/chat\/?)?$/,
    conversationPath: /^\/a\/chat\/s\/([\w-]+)\/?$/,
    preserveUnconfirmedResponse: true
  },
  doubao: {
    url: "https://www.doubao.com/chat",
    hosts: ["www.doubao.com"],
    path: /^\/chat(?:\/[^/]+)?\/?$/,
    newPath: /^\/chat\/?$/,
    temporaryPath: /^\/chat\/local_[^/]+\/?$/,
    conversationPath: /^\/chat\/(?!local_)([\w-]+)\/?$/,
    preserveUnconfirmedResponse: true
  },
  kimi: {
    url: "https://www.kimi.com/",
    hosts: ["www.kimi.com"],
    path: /^(?:\/|\/chat\/(?!history\/?$)[^/]+\/?)$/,
    newPath: /^\/$/,
    conversationPath: /^\/chat\/(?!history\/?$)([\w-]+)\/?$/,
    newSearch: "?chat_enter_method=new_chat"
  },
  qianwen: {
    url: "https://www.qianwen.com/",
    hosts: ["www.qianwen.com", "qianwen.com"],
    path: /^(?:\/|\/chat(?:\/[\w-]+)?\/?)$/,
    newPath: /^\/(?:chat\/?)?$/,
    conversationPath: /^\/chat\/([\w-]+)\/?$/,
    preserveUnconfirmedResponse: true
  }
}
const providerIds = Object.keys(websites)
const maxReplyLength = 28000
export const workspaceProtocol = 2
// 桌面桥接重连时，仍按原来的标签页和对话地址识别当前浏览器任务。
const taskSessions = new Map()
let connectionOpening = Promise.resolve()

function withConnectionWindow(action) {
  const opening = connectionOpening.then(action)
  connectionOpening = opening.catch(() => {})
  return opening
}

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

function conversationIdFromPath(provider, pathname) {
  return websites[provider].conversationPath?.exec(pathname)?.[1]
}

function taskScope({ mode, role, recordId, councilProtocol }) {
  const scope =
    mode === "council"
      ? `${councilProtocol === 3 ? "council-v3" : "council"}:${role}`
      : "consultation"
  // 同一模型的席位和不同记录分别占用自己的标签页。
  return recordId ? `${scope}:${recordId}` : scope
}

function savedConversation(provider, params) {
  const { pathname, origin, conversationId } = params
  if (typeof pathname !== "string" || !pathname.startsWith("/")) return null
  try {
    const siteOrigin = origin ?? new URL(websites[provider].url).origin
    const page = new URL(pathname, siteOrigin)
    const id = conversationIdFromPath(provider, page.pathname)
    return id &&
      allowedUrl(provider, page.href) &&
      page.origin === siteOrigin &&
      page.pathname === pathname &&
      (conversationId === undefined || conversationId === id)
      ? { page, id }
      : null
  } catch {
    return null
  }
}

function sessionInfo(sessionId, session) {
  return {
    sessionId,
    taskId: session.taskId,
    windowId: session.windowId,
    tabId: session.tabId,
    documentId: session.documentId,
    pathname: session.pathname,
    origin: session.origin,
    ...(session.recordId ? { recordId: session.recordId } : {}),
    ...(session.conversationId
      ? { conversationId: session.conversationId }
      : {})
  }
}

function supportsDeepSeekModeSync(reply) {
  if (reply?.ok !== true) return false
  // 早期适配器回传状态对象（或空值），但已支持发送前应用指定模式。
  return (
    reply.supportsDeepSeekModes === true ||
    reply.deepSeekModes === true ||
    (Object.hasOwn(reply, "deepSeekModes") &&
      typeof reply.deepSeekModes === "object" &&
      !Array.isArray(reply.deepSeekModes))
  )
}

function supportsDoubaoModeSync(reply) {
  return reply?.ok === true && reply.supportsDoubaoMode === true
}

function supportsQianwenSettingsSync(reply) {
  return reply?.ok === true && reply.supportsQianwenSettings === true
}

function validQianwenSettings(settings) {
  return (
    settings &&
    ["Qwen-快速", "Qwen3.7-Max"].includes(settings.model) &&
    (settings.conversationMode === undefined ||
      settings.conversationMode === "quick") &&
    typeof settings.thinkingResearch === "boolean"
  )
}

function matchesPageTransition(provider, previousPath, nextPath) {
  if (previousPath === nextPath) return true
  const website = websites[provider]
  return Boolean(
    (website.newPath?.test(previousPath) &&
      (website.temporaryPath?.test(nextPath) ||
        website.conversationPath?.test(nextPath))) ||
    (website.temporaryPath?.test(previousPath) &&
      website.conversationPath?.test(nextPath))
  )
}

function matchesResponsePage(provider, snapshotPage, page) {
  if (!snapshotPage) return true
  if (snapshotPage.origin !== page.origin) return false
  // 豆包首轮可能先经过 local_* 临时路由，再进入正式会话。
  return matchesPageTransition(provider, snapshotPage.pathname, page.pathname)
}

async function getConnectionWindow() {
  const { zhishuConnection: saved } =
    await chrome.storage.local.get("zhishuConnection")
  const { zhishuConnection: previous } =
    await chrome.storage.session.get("zhishuConnection")
  const registration = saved || previous
  const markerUrl = chrome.runtime.getURL("workspace.html")
  let window =
    registration &&
    (await chrome.windows
      .get(registration.windowId, { populate: true })
      .catch(() => null))
  if (
    !window?.tabs.some(
      (tab) =>
        tab.url === markerUrl ||
        (registration.providers[tab.id] &&
          allowedUrl(registration.providers[tab.id], tab.url))
    )
  ) {
    // 扩展重载或 Chrome 恢复窗口后，用智枢自己的页面找回工作窗口。
    const marker = (await chrome.tabs.query({ url: markerUrl })).find(
      (tab) => tab.url === markerUrl
    )
    window =
      marker &&
      (await chrome.windows
        .get(marker.windowId, { populate: true })
        .catch(() => null))
  }
  if (!window) return null
  const providers =
    registration?.windowId === window.id ? registration.providers : {}
  const scopes = registration?.windowId === window.id ? registration.scopes : {}
  return {
    windowId: window.id,
    tabs: window.tabs
      .filter((tab) => providers[tab.id])
      .map((tab) => ({
        tab,
        provider: providers[tab.id],
        scope: scopes?.[tab.id]
      }))
  }
}

async function ensureConnectionWindow() {
  let connection = await getConnectionWindow()
  if (!connection) {
    const window = await chrome.windows.create({
      url: chrome.runtime.getURL("workspace.html"),
      focused: true
    })
    if (!Number.isInteger(window?.id)) throw new Error("无法创建智枢连接窗口")
    connection = { windowId: window.id, tabs: [] }
  }
  return connection
}

async function openConnectionTab(provider, { tabId, excludeTabIds }) {
  const connection = await ensureConnectionWindow()
  const candidates = connection.tabs.filter(
    (page) => page.provider === provider
  )
  const excluded = Array.isArray(excludeTabIds) ? excludeTabIds.slice(0, 9) : []
  const existing = tabId
    ? candidates.find(({ tab }) => tab.id === tabId)
    : candidates.find(({ tab }) => !excluded.includes(tab.id))
  if (existing) {
    await chrome.windows.update(connection.windowId, { focused: true })
    await chrome.tabs.update(existing.tab.id, { active: true })
    return { tabId: existing.tab.id }
  }
  const tab = await createConnectionTab(connection, provider, true)
  await chrome.windows.update(connection.windowId, { focused: true })
  return { tabId: tab.id }
}

async function createConnectionTab(
  connection,
  provider,
  active,
  scope,
  url = websites[provider].url
) {
  const { windowId } = connection
  const tab = await chrome.tabs.create({
    windowId,
    url,
    active
  })
  if (!Number.isInteger(tab?.id)) throw new Error("无法在智枢连接窗口打开网页")
  await registerConnectionTab(connection, tab.id, provider, scope)
  return tab
}

async function registerConnectionTab(connection, tabId, provider, scope) {
  // 记录由智枢打开的标签页及其模式，扩展重连后继续使用原标签页。
  const providers = Object.fromEntries(
    connection.tabs.map((page) => [page.tab.id, page.provider])
  )
  const scopes = Object.fromEntries(
    connection.tabs
      .filter((page) => page.scope)
      .map((page) => [page.tab.id, page.scope])
  )
  providers[tabId] = provider
  if (scope) scopes[tabId] = scope
  await chrome.storage.local.set({
    zhishuConnection: { windowId: connection.windowId, providers, scopes }
  })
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
          "网页输入框内容与本次问题不一致，已停止发送，请在浏览器核对",
        "error.input_readback_mismatch":
          "网页未完整接收本次问题，已停止发送，请在浏览器核对输入框",
        "error.send_action_unavailable": "未找到此网页聊天框的发送按钮",
        "error.send_action_disabled": "网页发送按钮当前不可用",
        "error.send_unconfirmed": "网页未出现本次发送记录，请在浏览器核对",
        "error.submission_uncertain": "暂未确认网页是否接收，请核对当前会话",
        "error.conversation_loading":
          "网页历史消息尚未加载，请等当前会话加载完成",
        "error.conversation_changed":
          "任务标签页已切换会话，请回到本任务的对话",
        "error.conversation_not_empty":
          "网页已有对话内容，无法从空白会话开始任务",
        "error.response_in_progress": "此网页已有回答正在生成",
        "error.deepseek_mode_unconfirmed":
          "未能确认 DeepSeek 网页的深度思考或智能搜索设置，请核对开关后重试",
        "error.doubao_mode_unconfirmed":
          "未能确认豆包网页的快速或专家模式，请核对模式后重试",
        "error.doubao_requires_conversation":
          "豆包网页当前处于工作模式，请先切到「对话」，再选择快速或专家",
        "error.doubao_model_unavailable":
          "未在豆包网页找到可用的快速或专家选项，请打开豆包网页核对模型菜单",
        "error.doubao_model_menu_not_open":
          "豆包网页的快速／专家菜单未打开，请在网页核对该按钮后重试",
        "error.qianwen_mode_unconfirmed":
          "未能确认千问网页的模型设置，请核对网页模型下拉框后重试",
        "error.qianwen_send_network":
          "千问网页提示请求异常，请检查网络连接并核对当前会话",
        "error.human_verification_required":
          "千问网页弹出了人机验证，已暂停本次任务。请切到浏览器手动完成验证，再重新发送；扩展不会代做验证",
        // 其它站点也可能复用同一状态；文案不点名站点。
        "error.verification_required":
          "网页弹出了人机验证，已暂停本次任务。请切到浏览器手动完成验证后重试",
        "error.deepseek_send_network":
          "DeepSeek 网页提示网络异常，请在当前会话核对",
        "error.deepseek_response_stopped":
          "DeepSeek 网页已停止生成，请在当前会话核对",
        "error.prompt_not_inserted": "网页编辑器未接收问题",
        "error.send_failed": "网页未确认发送，请先在浏览器核对",
        "error.not_ready": "网页会话尚未就绪，请在浏览器检查是否需要登录",
        "error.input_not_found": "无法找到网页输入框",
        "error.no_response_text": "未读到本轮网页回答，请在浏览器核对",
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
  const startingTabs = new Set()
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
    if (!entry.session.pathname) taskSessions.delete(entry.sessionId)
    const reply = { type: "web-result", id, ...result }
    if (!entry.fullText || !result.data?.text) {
      send(reply)
      return
    }
    const serialized = JSON.stringify(reply)
    if (serialized.length <= maxReplyLength) {
      send(reply)
      return
    }
    if (new TextEncoder().encode(serialized).length > 8 * 1024 * 1024) {
      send({
        type: "web-result",
        id,
        error: "回答超过原生通信容量，请在网页查看原文。"
      })
      return
    }
    // 最终回答分片传输。流式预览仍限长，原文只在完成后一次写入。
    for (let start = 0; start < serialized.length; ) {
      let end = Math.min(start + maxReplyLength, serialized.length)
      if (/[\uD800-\uDBFF]/.test(serialized.charAt(end - 1))) end -= 1
      send({
        type: "web-result-part",
        id,
        text: serialized.slice(start, end),
        last: end === serialized.length
      })
      start = end
    }
  }

  function finishPageResponse(
    id,
    entry,
    page,
    snapshot,
    completionUnconfirmed,
    completionError,
    stopped = false
  ) {
    const { pathname, origin } = page
    const text = entry.fullText
      ? snapshot.text
      : snapshot.text.slice(0, maxReplyLength)
    const thinking =
      typeof snapshot.thinking === "string"
        ? snapshot.thinking.slice(0, maxReplyLength)
        : ""
    const conversationId = conversationIdFromPath(entry.provider, pathname)
    if (conversationId || !entry.session.conversationId) {
      entry.session.pathname = pathname
      entry.session.origin = origin
      entry.session.conversationId = conversationId
    }
    entry.session.documentId = entry.binding.documentId
    finish(id, {
      data: {
        text,
        truncated: text.length < snapshot.text.length,
        ...(thinking ? { thinking } : {}),
        ...(stopped ? { stopped: true } : {}),
        ...(completionUnconfirmed
          ? {
              completionUnconfirmed: true,
              responseState: "completion_unconfirmed",
              recoveryState: snapshot.recoveryState ?? "bound",
              ...(completionError ? { completionError } : {})
            }
          : websites[entry.provider].preserveUnconfirmedResponse
            ? { responseState: "completed" }
            : {}),
        ...(websites[entry.provider].preserveUnconfirmedResponse
          ? {
              diagnostics: {
                ...snapshot.diagnostics,
                completionEvidence: completionUnconfirmed
                  ? "end_unconfirmed"
                  : "response_done"
              }
            }
          : {}),
        session: sessionInfo(entry.sessionId, entry.session)
      }
    })
  }

  function finishWithSnapshot(id, entry, message) {
    const snapshot = entry.partialResponse
    if (snapshot) {
      finishPageResponse(
        id,
        entry,
        snapshot.page,
        snapshot,
        true,
        entry.provider === "deepseek" ? message : undefined,
        snapshot.stopped === true
      )
    } else {
      finish(id, { error: message })
    }
  }

  async function expireRequest(id, entry) {
    if (websites[entry.provider].preserveUnconfirmedResponse) {
      // 到期时向同一文档复读，保留比流式进度缓存更新的正文。
      let timer
      const current = await Promise.race([
        sendToPage(entry.binding, {
          action: "QUERY_PROVIDER_REQUEST_STATE",
          provider: entry.provider,
          workflowId: id,
          requestId: id
        }).catch(() => null),
        new Promise((resolve) => {
          timer = setTimeout(resolve, 1000)
        })
      ])
      clearTimeout(timer)
      if (pending.get(id) !== entry) return
      const partial = entry.partialResponse
      if (
        current?.submission === "submitted" &&
        typeof current.response === "string" &&
        current.response.trim() &&
        allowedUrl(entry.provider, current.pageUrl)
      ) {
        const page = new URL(current.pageUrl)
        if (
          (!entry.session.pathname ||
            (entry.session.origin === page.origin &&
              matchesPageTransition(
                entry.provider,
                entry.session.pathname,
                page.pathname
              ))) &&
          matchesResponsePage(entry.provider, partial?.page, page)
        ) {
          stopPage(id, entry)
          finishPageResponse(
            id,
            entry,
            page,
            {
              text: current.response,
              thinking: current.thinking || partial?.thinking,
              recoveryState: current.recoveryState,
              diagnostics: current.diagnostics,
              stopped: current.stopped === true || partial?.stopped === true
            },
            true,
            undefined,
            current.stopped === true || partial?.stopped === true
          )
          return
        }
      }
      if (partial) {
        stopPage(id, entry)
        finishPageResponse(
          id,
          entry,
          partial.page,
          partial,
          true,
          undefined,
          partial.stopped === true
        )
        return
      }
      stopPage(id, entry)
      finish(id, {
        data: {
          text: "",
          responseState:
            current?.submission === "submitted" ||
            entry.submission === "submitted"
              ? "body_unavailable"
              : "turn_unconfirmed",
          recoveryState: current?.recoveryState ?? "awaiting_turn",
          diagnostics: current?.diagnostics
        }
      })
      return
    }
    stopPage(id, entry)
    finish(id, { error: "等待网页回答超时，请在浏览器核对是否已发送" })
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
        binding.windowId !== sender.tab?.windowId ||
        binding.documentId !== sender.documentId
      )
        return
      const authenticated = message.payload?.loggedIn
      const guestReady = message.payload?.guestReady === true
      binding.loggedIn =
        typeof authenticated === "boolean" ? authenticated : undefined
      binding.guestReady = guestReady
      binding.status =
        authenticated === true || guestReady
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
    const pageUrl = message.pageUrl ?? sender.url
    if (!allowedUrl(provider, pageUrl)) return
    const page = new URL(pageUrl)
    const tracksSubmission = websites[provider].preserveUnconfirmedResponse
    if (
      message.action !== "RESPONSE_CHUNK" &&
      message.action !== "RESPONSE_DONE" &&
      !(
        message.action === "PROVIDER_REQUEST_STATE" &&
        (tracksSubmission || entry.session.recordId)
      )
    )
      return
    if (entry.session.windowId !== sender.tab.windowId) {
      finish(requestId, { error: "任务标签页已被移出智枢窗口" })
      return
    }
    if (
      entry.session.pathname &&
      (entry.session.origin !== page.origin ||
        !matchesPageTransition(provider, entry.session.pathname, page.pathname))
    ) {
      finish(requestId, { error: "网页已切换到另一段会话，本次请求已中断" })
      return
    }
    if (
      tracksSubmission &&
      !matchesResponsePage(provider, entry.partialResponse?.page, page)
    )
      return
    const submission = message.payload?.submission
    const conversationId = conversationIdFromPath(provider, page.pathname)
    if (
      entry.session.recordId &&
      conversationId &&
      !entry.session.conversationId &&
      (submission === "submitted" ||
        message.action === "RESPONSE_CHUNK" ||
        (message.action === "RESPONSE_DONE" &&
          !message.failed &&
          typeof message.payload === "string" &&
          (entry.fullText || !message.payload.startsWith("[Error:"))))
    ) {
      // 网页实际受理后绑定正式地址，并立即交给桌面端存档。
      Object.assign(entry.session, {
        pathname: page.pathname,
        origin: page.origin,
        conversationId,
        documentId: entry.binding.documentId
      })
      send({
        type: "web-progress",
        id: requestId,
        data: { session: sessionInfo(entry.sessionId, entry.session) }
      })
    }
    if (typeof message.turnLocator === "string" && message.turnLocator)
      entry.turnLocator ??= message.turnLocator
    if (message.action === "PROVIDER_REQUEST_STATE") {
      if (
        (submission === "uncertain" || submission === "submitted") &&
        entry.submission !== "submitted" &&
        entry.submission !== submission
      ) {
        // 首段正文出现前也保留提交证据，供页面提示和到期分类使用。
        entry.submission = submission
        send({ type: "web-progress", id: requestId, data: { submission } })
      }
      return
    }
    if (typeof message.payload !== "string") return
    const text = message.payload.slice(0, maxReplyLength)
    const truncated = text.length < message.payload.length
    if (message.action === "RESPONSE_CHUNK") {
      if ((tracksSubmission || entry.session.recordId) && text.trim()) {
        entry.partialResponse = {
          page,
          text: message.payload,
          turnLocator: entry.turnLocator,
          thinking: message.thinking || entry.partialResponse?.thinking,
          recoveryState: "bound",
          diagnostics: message.diagnostics,
          stopped: message.stopped === true
        }
      }
      send({
        type: "web-progress",
        id: requestId,
        data: {
          text,
          truncated,
          ...(message.thinking
            ? { thinking: message.thinking.slice(0, maxReplyLength) }
            : {}),
          ...(message.responseState
            ? {
                responseState: message.responseState,
                recoveryState: "bound",
                diagnostics: {
                  ...message.diagnostics,
                  completionEvidence: "awaiting_verified_end"
                }
              }
            : {})
        }
      })
    } else if (
      message.failed === true ||
      (!entry.fullText && text.startsWith("[Error:"))
    ) {
      finishWithSnapshot(requestId, entry, providerError(text))
    } else if (text.trim()) {
      finishPageResponse(
        requestId,
        entry,
        page,
        {
          text: message.payload,
          thinking: message.thinking || entry.partialResponse?.thinking,
          stopped: message.stopped === true
        },
        message.completionUnconfirmed === true,
        undefined,
        message.stopped === true
      )
    } else {
      finish(requestId, { error: "网页已结束生成，适配器没有读到回答" })
    }
  }

  async function recoverClosedTab(id, entry) {
    const isActive = () => pending.get(id) === entry && !closed
    try {
      const session = await restoreTaskSession(
        entry.provider,
        sessionInfo(entry.sessionId, entry.session),
        isActive,
        entry.scope
      )
      if (!session || !isActive()) return
      Object.assign(entry.session, session)
      const state = await waitForReadyPage(
        id,
        entry.provider,
        session,
        undefined,
        isActive,
        true
      )
      if (!isActive()) return
      if (
        !state ||
        !bindings.has(session.tabId) ||
        state.origin !== session.origin ||
        state.pathname !== session.pathname
      )
        throw new Error("网页未返回原会话")
      entry.binding = bindings.get(session.tabId)
      Object.assign(entry.session, { documentId: state.documentId })
      send({
        type: "web-progress",
        id,
        data: { session: sessionInfo(entry.sessionId, entry.session) }
      })
      if (entry.turnLocator && entry.prompt) {
        const reply = await sendToPage(entry.binding, {
          action: "RESUME_RESPONSE",
          provider: entry.provider,
          requestId: id,
          workflowId: id,
          payload: {
            text: entry.prompt,
            turnLocator: entry.turnLocator,
            pathname: session.pathname
          }
        })
        if (reply?.ok) return
      }
      finishWithSnapshot(id, entry, "已重新打开原会话，请在网页中核对这轮回答")
    } catch {
      if (isActive())
        finishWithSnapshot(id, entry, "原会话恢复失败，请在浏览器核对这轮回答")
    }
  }

  function onTabGone(tabId) {
    bindings.delete(tabId)
    for (const [id, session] of taskSessions) {
      if (session.tabId === tabId) taskSessions.delete(id)
    }
    for (const [id, entry] of pending) {
      if (entry.binding.tabId !== tabId) continue
      if (
        entry.session.recordId &&
        entry.session.conversationId &&
        !entry.recoveryAttempted
      ) {
        // 恢复阶段只读取已提交的轮次，不再次触发发送。
        entry.recoveryAttempted = true
        void recoverClosedTab(id, entry)
      } else {
        finishWithSnapshot(
          id,
          entry,
          "任务标签页已关闭，请在浏览器核对这轮回答"
        )
      }
    }
  }

  async function onTabUpdated(tabId, changes, tab) {
    if (changes.status !== "complete") return
    const binding = bindings.get(tabId)
    const requests = Array.from(pending).filter(
      ([, entry]) => entry.binding.tabId === tabId
    )
    const provider = binding?.provider || requests[0]?.[1].provider
    if (!provider) return
    const windowId = binding?.windowId || requests[0]?.[1].session.windowId

    // 站内切换会话地址也会触发加载事件，只有文档真正改变才会中断回复。
    const frames =
      tab.windowId === windowId && allowedUrl(provider, tab.url)
        ? await chrome.scripting
            .executeScript({
              target: { tabId, frameIds: [0] },
              func: () => location.href
            })
            .catch(() => [])
        : []
    const documentId = frames[0]?.documentId
    if (
      binding &&
      bindings.get(tabId) === binding &&
      binding.documentId !== documentId
    )
      bindings.delete(tabId)
    for (const [id, entry] of requests) {
      if (pending.get(id) !== entry || entry.binding.documentId === documentId)
        continue
      const snapshot = entry.partialResponse
      const url = frames[0]?.result
      if (
        (entry.turnLocator || snapshot?.turnLocator) &&
        documentId &&
        url &&
        new URL(url).origin ===
          (entry.session.origin || snapshot?.page.origin) &&
        new URL(url).pathname ===
          (entry.session.pathname || snapshot?.page.pathname)
      ) {
        if (snapshot) snapshot.recoveryState = "awaiting_turn"
        send({
          type: "web-progress",
          id,
          data: { recoveryState: "awaiting_turn" }
        })
        // 当前标签沿用同一会话时，在新文档恢复读取。
        entry.binding = { ...entry.binding, documentId }
        try {
          const state = await check(provider, tab)
          if (pending.get(id) !== entry) continue
          if (state.documentId === documentId) {
            const reply = await sendToPage(entry.binding, {
              action: "RESUME_RESPONSE",
              provider,
              requestId: id,
              workflowId: id,
              payload: {
                text: entry.prompt,
                turnLocator: entry.turnLocator || snapshot?.turnLocator,
                pathname: new URL(url).pathname
              }
            })
            if (reply?.ok) continue
          }
        } catch {
          // 恢复失败时保留已读正文。
        }
      }
      finishWithSnapshot(id, entry, "标签页已重新加载，请先核对网页会话")
    }
  }

  chrome.runtime.onMessage.addListener(onPageMessage)
  chrome.tabs.onRemoved.addListener(onTabGone)
  chrome.tabs.onUpdated.addListener(onTabUpdated)

  async function probe(provider, tab) {
    if (tab.status !== "complete" || tab.discarded)
      return { provider, tabId: tab.id, status: "checking" }
    if (!allowedUrl(provider, tab.url))
      return { provider, tabId: tab.id, status: "unavailable" }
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
      windowId: tab.windowId,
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
      let result = await sendToPage(binding, message).catch(() => null)
      if (
        !result?.ok ||
        (provider === "deepseek" && !supportsDeepSeekModeSync(result)) ||
        (provider === "doubao" && !supportsDoubaoModeSync(result)) ||
        (provider === "qianwen" && !supportsQianwenSettingsSync(result))
      ) {
        await chrome.scripting.executeScript({
          target: { tabId: tab.id, documentIds: [frame.documentId] },
          files: [`zhishu-adapters/${provider}.js`]
        })
        result = await sendToPage(binding, message)
      }
      await reported
      // SPA 切会话时首个状态报告可能是「未知」，等编辑器/账户入口挂载后
      // 会补发 ready。给一个短暂稳定窗口，避免连接卡片闪成「检查中」。
      if (binding.status === "checking") {
        const settleDeadline = Date.now() + 1600
        while (binding.status === "checking" && Date.now() < settleDeadline) {
          await new Promise((resolve) => setTimeout(resolve, 100))
        }
      }
      const page = new URL(frame.result)
      const website = websites[provider]
      return {
        provider,
        status: binding.status,
        ...(provider === "qianwen" && typeof binding.loggedIn === "boolean"
          ? { loggedIn: binding.loggedIn }
          : {}),
        ...(provider === "qianwen" && binding.guestReady === true
          ? { guestReady: true }
          : {}),
        tabId: tab.id,
        documentId: binding.documentId,
        url: page.href,
        pathname: page.pathname,
        origin: page.origin,
        ...(provider === "deepseek" && supportsDeepSeekModeSync(result)
          ? { supportsDeepSeekModes: true }
          : {}),
        ...(provider === "doubao" && supportsDoubaoModeSync(result)
          ? { supportsDoubaoMode: true }
          : {}),
        ...(provider === "qianwen" && supportsQianwenSettingsSync(result)
          ? { supportsQianwenSettings: true }
          : {}),
        fresh:
          (!page.search || page.search === website.newSearch) &&
          !page.hash &&
          (website.newPath
            ? website.newPath.test(page.pathname)
            : page.pathname === new URL(website.url).pathname)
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

  function reserveTaskTab(id, provider, params) {
    return withConnectionWindow(async () => {
      const connection = await getConnectionWindow()
      if (!starting.has(id)) return null
      if (!connection) throw new Error("请先在通政司打开智枢工作窗口")
      const pages = connection.tabs.filter((page) => page.provider === provider)
      if (!pages.length) throw new Error("请先在通政司打开此模型的网页")
      const scope = taskScope(params)
      const occupied = new Set([
        ...startingTabs,
        ...Array.from(pending.values(), ({ binding }) => binding.tabId)
      ])
      const assigned = pages.find((page) => page.scope?.key === scope)
      if (assigned) {
        if (occupied.has(assigned.tab.id))
          throw new Error("此模型正在当前模式的网页中回答")
        startingTabs.add(assigned.tab.id)
        return {
          tab: assigned.tab,
          scope,
          continueMode: assigned.scope.started
        }
      }
      const available = pages.filter(
        (page) =>
          !page.scope &&
          !occupied.has(page.tab.id) &&
          allowedUrl(provider, page.tab.url || page.tab.pendingUrl)
      )
      const existing =
        available.find((page) => page.tab.id === params.tabId) || available[0]
      let tab
      if (existing) {
        tab = existing.tab
        await registerConnectionTab(connection, tab.id, provider, {
          key: scope
        })
      } else {
        if (!pages.some((page) => page.scope))
          throw new Error("此模型的网页尚未就绪")
        tab = await createConnectionTab(connection, provider, false, {
          key: scope
        })
      }
      if (!starting.has(id)) return null
      startingTabs.add(tab.id)
      return { tab, scope, continueMode: false }
    })
  }

  function restoreTaskSession(
    provider,
    params,
    isActive = () => !closed,
    scope = taskScope(params)
  ) {
    const { sessionId, taskId, recordId } = params
    const saved = savedConversation(provider, params)
    if (!saved || !recordId || !taskId || !sessionId)
      throw new Error("找不到本任务的网页会话，请核对史馆记录")
    return withConnectionWindow(async () => {
      if (!isActive()) return null
      const cached = taskSessions.get(sessionId)
      if (
        cached &&
        (cached.provider !== provider ||
          (cached.recordId && cached.recordId !== recordId) ||
          cached.origin !== saved.page.origin ||
          cached.pathname !== saved.page.pathname)
      )
        throw new Error("网页会话已切换，请核对史馆记录")
      const connection = await ensureConnectionWindow()
      if (!isActive()) return null
      const existing = connection.tabs.find(
        ({ tab, provider: owner, scope: registered }) => {
          if (owner !== provider || !allowedUrl(provider, tab.url)) return false
          const page = new URL(tab.url)
          return (
            page.origin === saved.page.origin &&
            page.pathname === saved.page.pathname &&
            (registered?.key === scope || tab.id === cached?.tabId)
          )
        }
      )?.tab
      const tab =
        existing ??
        (await createConnectionTab(
          connection,
          provider,
          false,
          { key: scope, started: true },
          saved.page.href
        ))
      if (!isActive()) return null
      const session = {
        provider,
        taskId,
        recordId,
        tabId: tab.id,
        windowId: tab.windowId,
        origin: saved.page.origin,
        pathname: saved.page.pathname,
        conversationId: saved.id,
        documentId: cached?.tabId === tab.id ? cached.documentId : undefined
      }
      taskSessions.set(sessionId, session)
      return session
    })
  }

  async function waitForReadyPage(
    id,
    provider,
    session,
    previousDocumentId,
    isActive = () => starting.has(id) && !closed,
    readingExistingAnswer = false
  ) {
    const deadline = Date.now() + 25000
    while (isActive() && Date.now() < deadline) {
      const tab = await chrome.tabs.get(session.tabId).catch(() => null)
      if (!tab) throw new Error("新会话标签页已关闭")
      if (tab.windowId !== session.windowId)
        throw new Error("任务标签页已被移出智枢窗口")
      if (tab.status === "complete" && allowedUrl(provider, tab.url)) {
        const state = await check(provider, tab)
        if (state.status === "login-required") {
          throw new Error("请在浏览器登录此模型的账户，再开始新任务")
        }
        if (
          state.documentId &&
          state.documentId !== previousDocumentId &&
          (state.status === "ready" ||
            (readingExistingAnswer && state.status === "checking"))
        )
          return state
      }
      await new Promise((resolve) => setTimeout(resolve, 300))
    }
    if (isActive()) throw new Error("新会话页面尚未就绪，请检查浏览器")
    return null
  }

  async function prepareNewConversation(id, provider, session) {
    const state = await waitForReadyPage(id, provider, session)
    if (!state || !starting.has(id)) return null
    const composer = await sendToPage(state, {
      action: "CHECK_COMPOSER",
      provider
    })
    if (!starting.has(id)) return null
    if (!composer?.ok) throw new Error("网页输入框尚未就绪，请检查浏览器")
    if (composer.busy) throw new Error("此网页已有回答正在生成")
    if (state.fresh && !composer.hasConversation) return state

    const tab = await chrome.tabs.get(session.tabId)
    if (tab.windowId !== session.windowId || tab.url !== state.url)
      throw new Error("任务标签页已切换，请刷新连接后重试")
    if (!starting.has(id)) return null
    const url = websites[provider].url
    // 在已登记的标签页内进入空白会话，避免把前一任务的内容带入本次请求。
    if (tab.url !== url) await chrome.tabs.update(tab.id, { url })
    if (tab.url.split("#")[0] === url) await chrome.tabs.reload(tab.id)
    const fresh = await waitForReadyPage(
      id,
      provider,
      session,
      state.documentId
    )
    if (fresh && !fresh.fresh)
      throw new Error("网站打开了已有对话，请检查新会话入口")
    return fresh
  }

  async function execute({ id, method, params }) {
    if (method === "web-window") return Boolean(await getConnectionWindow())
    if (method === "web-status") {
      const scope = Array.isArray(params?.members)
        ? params.members.slice(0, 9)
        : []
      const allowed = scope.filter((member) =>
        providerIds.includes(member?.provider)
      )
      if (!allowed.length) return []
      const tabs = ((await getConnectionWindow())?.tabs || []).sort(
        ({ tab: a }, { tab: b }) =>
          Number(b.active) - Number(a.active) ||
          (b.lastAccessed || 0) - (a.lastAccessed || 0)
      )
      if (params.availabilityOnly) {
        return Promise.all(
          allowed.map(async ({ id: memberId, provider }) => {
            const results = await Promise.all(
              tabs
                .filter((page) => page.provider === provider)
                .map(({ tab }) => check(provider, tab))
            )
            const status =
              ["ready", "login-required", "checking", "unavailable"].find(
                (value) => results.some((item) => item.status === value)
              ) || "closed"
            const selected = results.find((item) => item.status === status)
            return {
              memberId,
              provider,
              status,
              ...(provider === "qianwen" &&
              typeof selected?.loggedIn === "boolean"
                ? { loggedIn: selected.loggedIn }
                : {}),
              ...(provider === "qianwen" && selected?.guestReady === true
                ? { guestReady: true }
                : {}),
              workspaceProtocol,
              deliberationProtocol: 3
            }
          })
        )
      }
      // 已开始的任务按会话编号检查自己的标签页，未绑定的席位使用连接窗口。
      const used = new Set()
      const assigned = allowed.map((member) => {
        const tab =
          !member.sessionId &&
          tabs.find(
            (page) =>
              page.tab.id === member.tabId &&
              page.provider === member.provider &&
              !used.has(page.tab.id)
          )?.tab
        if (tab) used.add(tab.id)
        return { member, tab }
      })
      return Promise.all(
        assigned.map(async ({ member, tab }) => {
          if (member.sessionId) {
            const session = taskSessions.get(member.sessionId)
            if (
              session?.provider === member.provider &&
              session.tabId === member.tabId
            ) {
              const current = await chrome.tabs
                .get(session.tabId)
                .catch(() => null)
              if (current?.windowId === session.windowId) tab = current
            }
          } else if (!tab && !member.tabId) {
            tab = tabs.find(
              (page) =>
                !used.has(page.tab.id) && page.provider === member.provider
            )?.tab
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
      if (params.sessionId) {
        if (
          params.recordId &&
          params.conversationId &&
          !savedConversation(provider, params)
        )
          throw new Error("网页会话地址无效，请核对史馆记录")
        if (params.recordId && savedConversation(provider, params)) {
          const session = await restoreTaskSession(provider, params)
          if (!session) return
          await chrome.windows.update(session.windowId, { focused: true })
          await chrome.tabs.update(session.tabId, { active: true })
          return {
            tabId: session.tabId,
            session: sessionInfo(params.sessionId, session)
          }
        }
        const session = taskSessions.get(params.sessionId)
        const tab =
          session?.provider === provider &&
          (await chrome.tabs.get(session.tabId).catch(() => null))
        const page =
          tab && allowedUrl(provider, tab.url) ? new URL(tab.url) : null
        if (
          !page ||
          tab.windowId !== session.windowId ||
          page.origin !== session.origin ||
          page.pathname !== session.pathname
        ) {
          throw new Error("本任务的网页会话已关闭或切换")
        }
        await chrome.windows.update(tab.windowId, { focused: true })
        await chrome.tabs.update(tab.id, { active: true })
        return { tabId: tab.id }
      }
      // 并行打开多个站点时，只创建一个连接窗口。
      return withConnectionWindow(() => openConnectionTab(provider, params))
    }
    if (method !== "web-send") throw new Error("未知智枢操作")
    const text = typeof params.text === "string" ? params.text : ""
    if (!text.trim() || text.length > 24000)
      throw new Error("问题为空或超过 24000 字")
    const startNew = params.startNew === true
    const durable =
      !startNew &&
      params.recordId &&
      websites[provider].conversationPath &&
      savedConversation(provider, params)
    if (!startNew && params.recordId && params.conversationId && !durable)
      throw new Error("网页会话地址无效，请核对史馆记录")
    const fullText = params.mode === "council" && params.councilProtocol === 3
    if (
      startNew &&
      (typeof params.taskId !== "string" ||
        !params.taskId ||
        params.taskId.length > 64)
    ) {
      throw new Error("缺少智枢任务编号，请更新桌面端")
    }
    let sessionId = startNew ? id : params.sessionId
    let session = taskSessions.get(sessionId)
    if (
      !startNew &&
      !durable &&
      (!session ||
        session.provider !== provider ||
        session.tabId !== params.tabId)
    ) {
      throw new Error("找不到本任务的网页会话，请从智枢开启新任务")
    }
    if (starting.has(id) || pending.has(id) || (startNew && session))
      throw new Error("任务请求已在处理")
    starting.add(id)
    let state
    let reservedTabId
    let requireEmptyThread = startNew
    try {
      if (startNew) {
        const reservation = await reserveTaskTab(id, provider, params)
        if (!reservation) return
        const { tab, scope } = reservation
        // V3 只在同一议题内复用显式绑定。新议题从空白会话开始。
        const continueMode =
          !params.recordId && !fullText && reservation.continueMode
        reservedTabId = tab.id
        const previous =
          continueMode &&
          [...taskSessions].find(([, entry]) => entry.tabId === tab.id)
        if (previous) sessionId = previous[0]
        session = {
          ...previous?.[1],
          provider,
          taskId: params.taskId,
          recordId: params.recordId,
          tabId: tab.id,
          windowId: tab.windowId
        }
        requireEmptyThread = !continueMode
        state = continueMode
          ? await waitForReadyPage(id, provider, session)
          : await prepareNewConversation(id, provider, session)
        if (state && requireEmptyThread && starting.has(id)) {
          await withConnectionWindow(async () => {
            const workspace = await getConnectionWindow()
            if (
              workspace?.windowId === session.windowId &&
              workspace.tabs.some((page) => page.tab.id === tab.id)
            ) {
              await registerConnectionTab(workspace, tab.id, provider, {
                key: scope,
                started: true
              })
            }
          })
        }
      } else if (durable) {
        session = await restoreTaskSession(
          provider,
          params,
          () => starting.has(id) && !closed
        )
        if (!session) return
        if (startingTabs.has(session.tabId))
          throw new Error("这个网页正在处理另一条问题")
        reservedTabId = session.tabId
        startingTabs.add(reservedTabId)
        state = await waitForReadyPage(id, provider, session)
      } else {
        if (startingTabs.has(session.tabId))
          throw new Error("这个网页正在处理另一条问题")
        reservedTabId = session.tabId
        startingTabs.add(reservedTabId)
        const tab = await chrome.tabs.get(session.tabId).catch(() => null)
        if (tab && tab.windowId !== session.windowId)
          throw new Error("任务标签页已被移出智枢窗口")
        if (tab && allowedUrl(provider, tab.url))
          state = await check(provider, tab)
      }
      if (state?.status === "ready") {
        const current = await chrome.tabs.get(session.tabId).catch(() => null)
        if (
          current?.windowId !== session.windowId ||
          current?.status !== "complete" ||
          current.url !== state.url
        ) {
          throw new Error("任务标签页已关闭或切换，请刷新连接后重试")
        }
      }
    } catch (error) {
      if (starting.delete(id)) throw error
      return
    } finally {
      if (reservedTabId !== undefined) startingTabs.delete(reservedTabId)
    }
    if (!starting.delete(id)) return
    if (closed || state?.status !== "ready") throw new Error("网页会话尚未就绪")
    if (
      provider === "deepseek" &&
      params.deepSeekModes &&
      !state.supportsDeepSeekModes
    )
      throw new Error("当前 DeepSeek 标签页无法同步模式，请刷新该网页后重试")
    if (provider === "doubao" && params.doubaoMode && !state.supportsDoubaoMode)
      throw new Error("当前豆包标签页无法同步快速/专家模式，请刷新该网页后重试")
    if (
      provider === "doubao" &&
      params.doubaoMode &&
      !["quick", "expert"].includes(params.doubaoMode)
    )
      throw new Error("豆包模式配置无效，请重新选择快速或专家模式")
    if (provider === "qianwen" && params.qianwenSettings) {
      if (!state.supportsQianwenSettings)
        throw new Error("当前千问标签页无法同步模型，请刷新该网页后重试")
      if (!validQianwenSettings(params.qianwenSettings))
        throw new Error("千问模型配置无效，请重新选择模型")
    }
    const binding = bindings.get(session.tabId)
    if (
      !binding ||
      binding.documentId !== state.documentId ||
      (!startNew && !durable && binding.documentId !== session.documentId) ||
      (session.pathname &&
        (state.pathname !== session.pathname ||
          state.origin !== session.origin))
    )
      throw new Error("网页会话已切换，请刷新连接后重新选择")
    if (durable) session.documentId = binding.documentId
    if (
      [...pending.values()].some(
        (entry) => entry.binding.tabId === binding.tabId
      )
    )
      throw new Error("这个网页正在回答另一条问题")
    if (startNew) {
      for (const [oldId, previous] of taskSessions) {
        if (previous.tabId === session.tabId) taskSessions.delete(oldId)
      }
      taskSessions.set(sessionId, session)
    }
    const timer = setTimeout(() => {
      const entry = pending.get(id)
      if (entry) void expireRequest(id, entry)
    }, 600000)
    pending.set(id, {
      provider,
      binding,
      timer,
      session,
      sessionId,
      fullText,
      scope: taskScope(params),
      ...(websites[provider].preserveUnconfirmedResponse || session.recordId
        ? { prompt: text }
        : {})
    })
    try {
      if (provider === "gemini")
        await chrome.tabs.update(binding.tabId, { active: true })
      if (!pending.has(id)) return
      const ack = await sendToPage(binding, {
        action: "SEND_MESSAGE",
        provider,
        workflowId: id,
        requestId: id,
        payload: {
          text,
          pathname: state.pathname,
          requireEmptyThread,
          ...(provider === "deepseek" && params.deepSeekModes
            ? { deepSeekModes: params.deepSeekModes }
            : {}),
          ...(provider === "doubao" && params.doubaoMode
            ? { doubaoMode: params.doubaoMode }
            : {}),
          ...(provider === "qianwen" && params.qianwenSettings
            ? { qianwenSettings: params.qianwenSettings }
            : {})
        }
      })
      if (!ack?.ok && !ack?.failureAlreadyReported) {
        finish(id, {
          error: ack?.error
            ? providerError(`[Error: ${ack.error}]`)
            : "网页未确认受理，请在浏览器核对本次消息"
        })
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
      startingTabs.clear()
    }
  }
}
