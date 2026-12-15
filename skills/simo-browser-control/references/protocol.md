# SIMO 直连协议 v1

在 `chrome://extensions` 加载构建后的 SIMO 目录。在 AI-Manager 的「工具 → SIMO」可将 `simo-browser-control` 安装到「我管理的技能」，也可导出 ZIP，将解压后的 Skill 目录安装到外部 Agent 的 Skill 目录。随包的 `scripts/simo.cjs` 可直接用 Node.js 20 或以上版本运行。

扩展启动时和定期唤醒时主动连接 `ws://127.0.0.1:38471/simo/v1`。WebSocket 子协议为 `simo.v1`，每帧是一条 JSON-RPC 2.0 消息，上限 256 KiB。扩展以 `session.hello` 提供协议版本、扩展版本及实例 ID，监听器回传 `session.hello`，扩展发送 `session.ready` 后接受调用。`session.ping` 和 `session.pong` 用于维持连接。直连信任使用该端口的本机进程。

使用 `node scripts/simo.cjs <method> <json>` 调用。可用 `-` 代替 JSON 参数，从标准输入传 JSON。工具会启动或复用本机监听器。`serve` 可在前台启动监听器并查看固定端口错误。

| 方法                              | 参数及结果                                                                |
| --------------------------------- | ------------------------------------------------------------------------- |
| `listener.status`                 | 空参数，返回监听和协议状态                                                |
| `instances.wait`                  | 可选 `instanceId`、`timeoutMs`，返回在线实例引用                          |
| `instances.list`                  | 空参数，返回在线实例引用与扩展版本                                        |
| `session.status`                  | `clientId` 与可选 `instanceId`，返回当前状态                              |
| `takeover.start`                  | `clientId` 与可选 `instanceId`，返回接管引用、当前目标和权限              |
| `tools.list`                      | `clientId` 与可选 `instanceId`，返回工具的 Schema 和可用性                |
| `tools.call`                      | `clientId`、`takeoverId`、`requestId`、`tool`、`args` 与可选 `instanceId` |
| `events.read`                     | `clientId` 与可选 `instanceId`、`after`，读取本客户端的最近事件           |
| `task.cancel`、`takeover.release` | `clientId`、`takeoverId` 与可选 `instanceId`，取消并释放                  |

例如，调用 `tools.call` 读取当前文档时把 `tool` 设为 `inspect_page`，把 `args` 设为 `{}`。填写文本时使用 `fill_element`，参数形如 `{"target":{"ref":"本次观察返回的 UUID"},"text":"示例"}`。每次调用返回 `{"ok":true,"result":...}` 或 `{"ok":false,"error":{"code":"…","message":"…"}}`。

单次接管只授权当时活动标签的当前文档。导航、断线和目标页关闭会结束接管。点击及填写需要用户在悬浮框上批准。同一接管内重用相同 `requestId` 会取得原请求的结果。扩展使用已有动作账本来阻止尚保留凭据的已派发请求重复执行。`PORT_IN_USE` 表示端口已被占用，`EXTENSION_OFFLINE` 表示浏览器尚未连上，`TAKEOVER_BUSY` 表示当前配置已有接管，`TOOL_UNAVAILABLE` 表示工具当前未开放。`OUTCOME_UNKNOWN` 时读取 `read_action_receipts` 和页面证据核对实际结果。
