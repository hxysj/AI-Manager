// 一个已授权标签共用一条调试连接，网络采集和页面操作都使用它。
const sessions = new Map()
const sensitiveName =
  /authorization|cookie|api[-_]?key|token|password|passwd|secret|credential|session|csrf|xsrf|otp/i
const textMime = /json|javascript|xml|html|css|text|graphql|form-urlencoded/i
const budget = new TextEncoder()

function safeUrl(input) {
  if (!input) return ""
  try {
    const url = new URL(input)
    if (!["http:", "https:"].includes(url.protocol)) return `${url.protocol}`
    url.username = ""
    url.password = ""
    url.hash = ""
    for (const key of url.searchParams.keys()) {
      if (sensitiveName.test(key)) url.searchParams.set(key, "[REDACTED]")
    }
    return url.href.slice(0, 2000)
  } catch {
    return ""
  }
}

function safeHeaders(headers) {
  return Object.fromEntries(
    Object.entries(headers || {})
      .slice(0, 40)
      .map(([name, value]) => [
        name,
        sensitiveName.test(name)
          ? "[REDACTED]"
          : /^(referer|location)$/i.test(name)
            ? safeUrl(value)
            : String(value).slice(0, 320)
      ])
  )
}

function safeBody(value, mimeType, limit) {
  let text = String(value)
  if (/json/i.test(mimeType)) {
    try {
      const body = JSON.parse(text)
      text = JSON.stringify(body, (key, item) =>
        sensitiveName.test(key) ? "[REDACTED]" : item
      )
    } catch {
      return { state: "unavailable" }
    }
  } else {
    text = text.replace(
      /(["']?([\w-]+)["']?\s*[:=]\s*)("(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|[^,;&\s}\]"'<>]+)/g,
      (match, prefix, key) =>
        sensitiveName.test(key) ? `${prefix}[REDACTED]` : match
    )
  }
  const truncated = text.length > limit
  const length = /[\uDC00-\uDFFF]/.test(text.charAt(limit)) ? limit - 1 : limit
  return { body: text.slice(0, length), truncated, state: "available" }
}

export async function closeDebugger(tabId) {
  const session = sessions.get(tabId)
  if (!session) return
  // 清理期间保留记录，后续连接需等旧会话释放。
  session.closing ??= session.ready
    .then(() => chrome.debugger.detach(session.target))
    .catch(() => {})
    .finally(() => {
      if (sessions.get(tabId) === session) sessions.delete(tabId)
    })
  await session.closing
}

export function closeAllDebuggers() {
  return Promise.all([...sessions.keys()].map(closeDebugger))
}

export function closeDebuggerAfterNavigation(tabId, url) {
  const session = sessions.get(tabId)
  if (
    session &&
    url !== session.origin &&
    !url.startsWith(`${session.origin}/`)
  )
    return closeDebugger(tabId)
}

export async function browserDebugger(page) {
  let session = sessions.get(page.tabId)
  if (session && (session.origin !== page.origin || session.closing)) {
    await closeDebugger(page.tabId)
    session = sessions.get(page.tabId)
  }
  if (!session) {
    const target = { tabId: page.tabId }
    session = {
      target,
      origin: page.origin,
      sequence: 0,
      dropped: 0,
      records: [],
      pending: new Map(),
      contexts: new Map(),
      send: (method, params = {}) =>
        chrome.debugger.sendCommand(target, method, params)
    }
    const current = session
    current.ready = (async () => {
      let attached = false
      try {
        await chrome.debugger.attach(target, "1.3")
        attached = true
        await current.send("Page.enable")
        await current.send("Network.enable", {
          maxTotalBufferSize: 4 * 1024 * 1024,
          maxResourceBufferSize: 512 * 1024,
          maxPostDataSize: 12000
        })
      } catch (error) {
        if (attached) await chrome.debugger.detach(target).catch(() => {})
        if (sessions.get(page.tabId) === current) sessions.delete(page.tabId)
        throw new Error(`无法开启 Chrome 网页调试：${error.message}`)
      }
    })()
    sessions.set(page.tabId, current)
  }
  await session.ready
  if (session.closing || sessions.get(page.tabId) !== session)
    throw new Error("Chrome 网页调试连接已关闭")
  return session
}

chrome.debugger.onDetach.addListener(({ tabId }) => {
  sessions.delete(tabId)
})

chrome.debugger.onEvent.addListener(({ tabId }, method, params) => {
  const session = sessions.get(tabId)
  if (!session || session.closing) return
  if (method === "Runtime.executionContextsCleared") {
    session.contexts.clear()
    return
  }
  if (method === "Runtime.executionContextCreated") {
    const { context } = params
    if (context.auxData?.isDefault && context.uniqueId)
      session.contexts.set(context.id, context)
    return
  }
  if (method === "Runtime.executionContextDestroyed") {
    session.contexts.delete(params.executionContextId)
    return
  }
  const { requestId } = params
  if (method === "Network.requestWillBeSent") {
    const { request } = params
    try {
      if (new URL(params.documentURL).origin !== session.origin) return
    } catch {
      return
    }
    const requestHeaders = safeHeaders(request.headers)
    const contentType =
      Object.entries(requestHeaders).find(
        ([name]) => name.toLowerCase() === "content-type"
      )?.[1] || ""
    const post =
      typeof request.postData === "string"
        ? safeBody(request.postData, contentType, 12000)
        : undefined
    const record = {
      sequence: ++session.sequence,
      requestId,
      url: safeUrl(request.url),
      method: request.method,
      resourceType: params.type,
      initiator: safeUrl(params.initiator?.url),
      requestHeaders,
      requestBody: post?.body,
      requestBodyTruncated: post?.truncated,
      startedAt: Date.now()
    }
    const previous = session.pending.get(requestId)
    if (previous && params.redirectResponse) {
      const { status, statusText, mimeType, url, headers } =
        params.redirectResponse
      previous.response = {
        status,
        statusText,
        mimeType,
        url: safeUrl(url),
        headers: safeHeaders(headers),
        receivedAt: record.startedAt,
        bodyState: "unavailable"
      }
      previous.finishedAt = record.startedAt
      previous.durationMs = previous.finishedAt - previous.startedAt
    }
    session.pending.set(requestId, record)
    session.records.push(record)
    if (session.records.length > 240) {
      const [removed] = session.records.splice(0, 1)
      if (session.pending.get(removed.requestId) === removed)
        session.pending.delete(removed.requestId)
      session.dropped++
    }
    return
  }
  const record = session.pending.get(requestId)
  if (!record) return
  if (method === "Network.responseReceived") {
    const { status, statusText, mimeType, url, headers } = params.response
    record.response = {
      status,
      statusText,
      mimeType,
      url: safeUrl(url),
      headers: safeHeaders(headers),
      receivedAt: Date.now(),
      bodyState: "pending"
    }
    return
  }
  if (!["Network.loadingFinished", "Network.loadingFailed"].includes(method))
    return
  session.pending.delete(requestId)
  record.finishedAt = Date.now()
  record.durationMs = record.finishedAt - record.startedAt
  if (method === "Network.loadingFailed") {
    record.failed = params.errorText || "网络请求失败"
    if (record.response) record.response.bodyState = "unavailable"
    return
  }
  const response = record.response
  if (!response) return
  if (
    !textMime.test(response.mimeType) ||
    params.encodedDataLength > 512 * 1024
  ) {
    response.bodyState = "filtered"
    return
  }
  void session.send("Network.getResponseBody", { requestId }).then(
    ({ body, base64Encoded }) => {
      if (base64Encoded) {
        response.bodyState = "filtered"
        return
      }
      const safe = safeBody(body, response.mimeType, 20000)
      response.body = safe.body
      response.bodyTruncated = safe.truncated
      response.bodyState = safe.state
    },
    () => {
      response.bodyState = "unavailable"
    }
  )
})

export function inspectNetwork(page, session, args) {
  const { since = 0, limit = 50, clear, includeBodies = true } = args
  if (clear) session.records.length = 0
  const requests = []
  let nextSince = clear ? session.sequence : since
  let bytes = 0
  for (const record of session.records) {
    if (record.sequence <= since) continue
    const item = {
      ...record,
      requestBody: includeBodies ? record.requestBody : undefined,
      response: record.response
        ? {
            ...record.response,
            body: includeBodies ? record.response.body : undefined
          }
        : undefined
    }
    const size = budget.encode(JSON.stringify(item)).length
    if (
      requests.length >= limit ||
      (requests.length && bytes + size > 192 * 1024)
    )
      break
    requests.push(item)
    bytes += size
    nextSince = item.sequence
  }
  return {
    tabId: page.id,
    capturedAt: Date.now(),
    requests,
    dropped: session.dropped,
    nextSince,
    hasMore:
      !clear && session.records.some((record) => record.sequence > nextSince)
  }
}

export async function executePageScript(session, script, requireDocument) {
  session.runtime ??= session.send("Runtime.enable").catch((error) => {
    session.runtime = null
    throw error
  })
  await session.runtime
  const { frameTree } = await session.send("Page.getFrameTree")
  const context = [...session.contexts.values()].find(
    (item) =>
      item.auxData.frameId === frameTree.frame.id &&
      item.origin === session.origin
  )
  if (!context) throw new Error("当前网页的脚本上下文已失效")
  let expression = script
  const compiled = await session.send("Runtime.compileScript", {
    expression,
    sourceURL: "simo-page-script",
    persistScript: false,
    executionContextId: context.id
  })
  // 只在编译失败时改用异步函数体，运行时异常不重放。
  if (compiled.exceptionDetails) expression = `(async () => {\n${script}\n})()`
  await requireDocument()
  const { result, exceptionDetails } = await session.send("Runtime.evaluate", {
    expression,
    uniqueContextId: context.uniqueId,
    returnByValue: true,
    awaitPromise: true,
    userGesture: true
  })
  if (exceptionDetails)
    throw new Error(
      exceptionDetails.exception?.description || exceptionDetails.text
    )
  const value = result.value ?? result.unserializableValue ?? null
  const serialized = JSON.stringify(value)
  return serialized.length > 32000 || budget.encode(serialized).length > 65536
    ? { text: serialized.slice(0, 16000), truncated: true }
    : value
}
