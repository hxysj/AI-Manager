import { spawn } from "node:child_process"
import { randomUUID } from "node:crypto"
import { readFileSync } from "node:fs"
import { createServer } from "node:http"
import { setTimeout as delay } from "node:timers/promises"
import { WebSocketServer } from "ws"
import {
  direct,
  directAddress,
  directSubprotocol,
  fault,
  object,
  uuid
} from "../../../extensions/simo/direct-protocol.js"

const commandPath = `${direct.path}/command`
const marker = "simo-local-cli"
const commands = new Set([
  "session.status",
  "tools.list",
  "takeover.start",
  "tools.call",
  "task.cancel",
  "takeover.release"
])
const failure = (error) => ({
  ok: false,
  error: { code: error.code || "LOCAL_ERROR", message: error.message }
})

async function serve() {
  const peers = new Map()
  let lastCommand = Date.now()
  const wss = new WebSocketServer({
    noServer: true,
    maxPayload: direct.maxBytes,
    perMessageDeflate: false
  })
  const server = createServer({ requestTimeout: 10_000 }, async (req, res) => {
    if (
      req.socket.remoteAddress !== direct.host ||
      req.headers.host !== directAddress ||
      req.headers.origin !== undefined ||
      req.headers["sec-fetch-site"] !== undefined ||
      req.headers["x-simo-client"] !== marker ||
      req.method !== "POST" ||
      req.url !== commandPath ||
      req.headers["content-type"] !== "application/json"
    ) {
      res.writeHead(403).end()
      return
    }
    try {
      lastCommand = Date.now()
      const chunks = []
      let size = 0
      for await (const chunk of req) {
        size += chunk.length
        if (size > direct.maxBytes) throw fault("INVALID_ARGS", "请求体过大")
        chunks.push(chunk)
      }
      let request
      try {
        request = JSON.parse(Buffer.concat(chunks))
      } catch {
        throw fault("INVALID_ARGS", "请求体必须是 JSON")
      }
      const result = await command(request)
      write(res, { ok: true, result })
    } catch (error) {
      if (!res.destroyed) write(res, failure(error))
    }
  })
  server.on("upgrade", (req, socket, head) => {
    if (
      req.socket.remoteAddress !== direct.host ||
      req.headers.host !== directAddress ||
      req.url !== direct.path ||
      req.headers.origin !== `chrome-extension://${direct.extensionId}` ||
      req.headers["sec-websocket-protocol"] !== directSubprotocol
    ) {
      socket.end("HTTP/1.1 403 Forbidden\r\nConnection: close\r\n\r\n")
      return
    }
    wss.handleUpgrade(req, socket, head, accept)
  })

  function write(res, payload) {
    res
      .writeHead(200, {
        "content-type": "application/json; charset=utf-8",
        "cache-control": "no-store",
        "x-simo-server": directSubprotocol
      })
      .end(JSON.stringify(payload))
  }

  async function command(request) {
    if (
      !object(request) ||
      typeof request.method !== "string" ||
      !object(request.params)
    )
      throw fault("INVALID_ARGS", "需要提供方法和参数对象")
    const { method, params } = request
    const { instanceId } = params
    if (
      instanceId !== undefined &&
      (typeof instanceId !== "string" || !uuid.test(instanceId))
    )
      throw fault("INVALID_ARGS", "instanceId 必须是 UUID")
    if (method === "listener.status")
      return { version: direct.version, listening: true }
    if (method === "instances.list")
      return {
        instances: [...peers.values()].map(({ id, extensionVersion }) => ({
          instanceId: id,
          extensionVersion
        }))
      }
    if (method === "instances.wait") {
      const timeout = params.timeoutMs ?? 40_000
      if (!Number.isInteger(timeout) || timeout < 0 || timeout > 60_000)
        throw fault("INVALID_ARGS", "timeoutMs 取值为 0 至 60000")
      const end = Date.now() + timeout
      while (
        !(instanceId ? peers.has(instanceId) : peers.size > 0) &&
        Date.now() < end
      )
        await delay(100)
      return { instanceId: select(instanceId).id }
    }
    const peer = select(instanceId)
    const { clientId, ...forward } = params
    if (typeof clientId !== "string" || !uuid.test(clientId))
      throw fault("INVALID_ARGS", "clientId 必须是 UUID")
    if (method === "events.read") {
      const after = params.after ?? 0
      if (!Number.isSafeInteger(after) || after < 0)
        throw fault("INVALID_ARGS", "after 必须是非负整数")
      return {
        cursor: peer.cursor,
        events: peer.events.filter(
          (event) => event.clientId === clientId && event.cursor > after
        )
      }
    }
    if (!commands.has(method)) throw fault("METHOD_NOT_FOUND", "未知本机命令")
    return peer.request(method, { ...forward, clientId })
  }

  function select(id) {
    if (id ? !peers.has(id) : !peers.size)
      throw fault(
        "EXTENSION_OFFLINE",
        "等待 SIMO 扩展连接，请确认 Chrome 正在运行且已加载 SIMO"
      )
    if (!id && peers.size !== 1)
      throw fault(
        "INSTANCE_REQUIRED",
        "有多个 SIMO 实例，请使用 instances.list 选择"
      )
    return id ? peers.get(id) : peers.values().next().value
  }

  function accept(ws) {
    let hello
    let lastMessage = Date.now()
    const pending = new Map()
    const peer = {
      cursor: 0,
      events: [],
      request(method, params) {
        if (pending.size >= 16) throw fault("QUEUE_FULL", "扩展待完成请求过多")
        const id = randomUUID()
        return new Promise((resolve, reject) => {
          const timer = setTimeout(() => {
            pending.delete(id)
            reject(
              fault("REQUEST_TIMEOUT", "扩展返回超时，请查询状态及动作凭据")
            )
          }, 72_000)
          pending.set(id, {
            resolve,
            reject,
            timer,
            method,
            clientId: params.clientId
          })
          ws.send(
            JSON.stringify({ jsonrpc: "2.0", id, method, params }),
            (error) => {
              if (error) ws.terminate()
            }
          )
        })
      }
    }
    const notify = (method, params) =>
      ws.send(JSON.stringify({ jsonrpc: "2.0", method, params }))
    const lease = setInterval(() => {
      if (Date.now() - lastMessage >= (peer.id ? direct.leaseMs : 5000))
        ws.terminate()
    }, 5000)
    ws.on("message", (buffer, binary) => {
      let message
      try {
        if (binary) return ws.close(1003)
        message = JSON.parse(buffer)
        if (message?.jsonrpc !== "2.0") return ws.close(1002)
        if (!peer.id) {
          if (
            !hello &&
            message.method === "session.hello" &&
            message.params?.version === direct.version &&
            typeof message.params.instanceId === "string" &&
            uuid.test(message.params.instanceId) &&
            typeof message.params.extensionVersion === "string" &&
            message.params.extensionVersion.length <= 32
          ) {
            hello = message.params
            notify("session.hello", { version: direct.version })
            return
          }
          if (
            !hello ||
            message.method !== "session.ready" ||
            peers.has(hello.instanceId)
          )
            return ws.close(1002)
          peer.id = hello.instanceId
          peer.extensionVersion = hello.extensionVersion
          peers.set(peer.id, peer)
          lastMessage = Date.now()
          return
        }
        if (message.method === "session.ping") {
          lastMessage = Date.now()
          notify("session.pong", {})
          return
        }
        if (
          message.method &&
          peer.owner &&
          peer.owner.takeoverId === message.params?.takeoverId
        ) {
          peer.events.push({
            cursor: ++peer.cursor,
            method: message.method,
            clientId: peer.owner.clientId,
            params: message.params
          })
          if (peer.events.length > 64) peer.events.shift()
          if (message.method === "task.ended") peer.owner = null
          return
        }
        const request = pending.get(message.id)
        if (!request) return
        pending.delete(message.id)
        clearTimeout(request.timer)
        if (message.error)
          request.reject(
            fault(
              message.error.data?.code ?? "TOOL_FAILED",
              message.error.message
            )
          )
        else {
          if (request.method === "takeover.start" && message.result?.takeoverId)
            peer.owner = {
              clientId: request.clientId,
              takeoverId: message.result.takeoverId
            }
          request.resolve(message.result)
        }
      } catch {
        ws.close(1002)
      }
    })
    ws.on("error", () => ws.terminate())
    ws.on("close", () => {
      clearInterval(lease)
      if (peers.get(peer.id) === peer) peers.delete(peer.id)
      for (const { timer, reject } of pending.values()) {
        clearTimeout(timer)
        reject(fault("SESSION_CLOSED", "扩展已断开，请查询状态及动作凭据"))
      }
      pending.clear()
    })
  }

  await new Promise((resolve, reject) => {
    server.once("error", reject)
    server.listen(direct.port, direct.host, resolve)
  }).catch((error) => {
    if (error.code === "EADDRINUSE")
      throw fault("PORT_IN_USE", "SIMO 固定回环端口已被占用")
    throw error
  })
  const stop = () => {
    for (const ws of wss.clients) ws.terminate()
    server.close()
    clearInterval(idle)
  }
  const idle = setInterval(() => {
    if (Date.now() - lastCommand >= 10 * 60_000) stop()
  }, 30_000)
  process.once("SIGINT", stop)
  process.once("SIGTERM", stop)
  console.log(
    JSON.stringify({
      ok: true,
      result: { listening: true, version: direct.version }
    })
  )
}

async function request(method, params, timeout = 75_000) {
  const response = await fetch(`http://${directAddress}${commandPath}`, {
    method: "POST",
    headers: { "content-type": "application/json", "x-simo-client": marker },
    body: JSON.stringify({ method, params }),
    signal: AbortSignal.timeout(timeout)
  })
  if (response.headers.get("x-simo-server") !== directSubprotocol)
    throw fault("PORT_IN_USE", "回环端口上的服务与此 SIMO 协议不兼容")
  return response.json()
}

async function ensureListener() {
  try {
    await request("listener.status", {}, 700)
    return
  } catch (error) {
    if (error.code === "PORT_IN_USE" || error.cause?.code !== "ECONNREFUSED")
      throw fault("PORT_IN_USE", "回环端口上的服务无响应或协议不兼容")
  }
  const child = spawn(process.execPath, [process.argv[1], "serve"], {
    detached: true,
    stdio: "ignore",
    windowsHide: true
  })
  child.on("error", () => {})
  child.unref()
  for (let attempt = 0; attempt < 20; attempt++) {
    await delay(100)
    try {
      await request("listener.status", {}, 500)
      return
    } catch (error) {
      if (error.code === "PORT_IN_USE") throw error
    }
  }
  throw fault("LISTENER_UNAVAILABLE", "未能启动本机监听，请运行 serve 查看错误")
}

async function main() {
  const [, , method, input] = process.argv
  if (method === "serve") return serve()
  if (method === "new-id")
    return console.log(
      JSON.stringify({ ok: true, result: { id: randomUUID() } })
    )
  if (
    !method ||
    (!commands.has(method) &&
      ![
        "instances.list",
        "instances.wait",
        "listener.status",
        "events.read"
      ].includes(method))
  )
    throw fault(
      "METHOD_NOT_FOUND",
      "请提供协议方法名，如 instances.wait 或 tools.list"
    )
  let params
  try {
    params =
      input === undefined
        ? {}
        : JSON.parse(
            input === "-"
              ? readFileSync(0, "utf8").replace(/^\uFEFF/, "")
              : input
          )
    if (!object(params)) throw new Error()
  } catch {
    throw fault(
      "INVALID_ARGS",
      "参数应为单个 JSON 对象，使用 - 可从标准输入读取"
    )
  }
  await ensureListener()
  const result = await request(method, params)
  console.log(JSON.stringify(result))
  if (!result.ok) process.exitCode = 1
}

main().catch((error) => {
  console.log(JSON.stringify(failure(error)))
  process.exitCode = 1
})
