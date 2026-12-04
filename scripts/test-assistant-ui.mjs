import assert from "node:assert/strict"
import { readFileSync } from "node:fs"
import { createRequire } from "node:module"
import {
  parse,
  compileScript,
  compileTemplate,
  compileStyleAsync
} from "@vue/compiler-sfc"
import { transformSync } from "esbuild"

// 真实挂载 Vue 助手和 JSON 工具，仅模拟 IPC 与浏览器宿主。
const require = createRequire(import.meta.url)
const vue = require("vue")
const realComponents = new Map()
const markdownModules = {
  micromark: await import("micromark"),
  "micromark-extension-gfm": await import("micromark-extension-gfm")
}
let publicMemoryText = ""
const listeners = new Set()
const desktopOpenListeners = new Set()
const editorListeners = new Set()
const localListeners = new Set()
const settingsListeners = new Set()
const calls = []
const replies = []
const claimed = new Set()
const messageResolvers = new Map()
let delayedMessages = false
let deferListener
let threadCounter = 2
let pendingEditors = []
const threads = [
  { id: "t1", title: "已有对话", updatedAt: "2026-11-13T00:00:00Z" },
  { id: "t2", title: "另一个对话", updatedAt: "2026-11-13T00:00:00Z" }
]
const baseTask = {
  runId: "old-run",
  threadId: "t1",
  status: "completed",
  message: "重复指令",
  text: "已完成",
  tools: []
}
const history = [
  {
    id: "earlier-user",
    role: "user",
    content: {
      parts: [
        { type: "text", text: "重复指令" },
        {
          type: "file",
          mimeType: "image/png",
          data: "data:image/png;base64,iVBORw0KGgo="
        }
      ]
    }
  },
  {
    id: "earlier-answer",
    role: "assistant",
    content: {
      parts: [
        { type: "text", text: "上一次回答" },
        {
          type: "tool-invocation",
          toolInvocation: {
            toolCallId: "old-tool",
            toolName: "assistant_workspace_files",
            args: { path: "报告.md" },
            result: { saved: "报告.md" },
            state: "result"
          }
        }
      ]
    },
    error: "上游返回 HTTP 502（Bad Gateway）"
  },
  {
    id: "old-run",
    role: "user",
    content: {
      parts: [{ type: "text", text: "重复指令" }],
      metadata: {
        modelSwitch: {
          from: { model: "old-model", targetId: "codex-provider" },
          to: { model: "agent-model", targetId: "codex-provider" }
        }
      }
    }
  },
  {
    id: "old-answer",
    role: "assistant",
    content: { parts: [{ type: "text", text: "已完成" }] }
  }
]
const emit = (event) => {
  for (const callback of listeners) callback(event)
}
let installedAssistantModels = []
const assistantApi = {
  reasoningOptions: async () => ({
    levels: ["low", "medium", "high"],
    defaultEffort: "low"
  }),
  attachWorkspaceFiles: async (paths, workspaceId) => {
    calls.push(["attach", { paths, workspaceId }])
    return {
      files: [{ name: "示例.pdf", path: "attachments/test/示例.pdf", size: 16 }]
    }
  },
  catalog: async () => ({
    providers: [
      {
        id: "codex-provider",
        name: "API",
        runtimeConfig: { mainModel: "agent-model" }
      },
      {
        id: "claude-provider",
        name: "Claude",
        runtimeConfig: { mainModel: "claude-model" }
      },
      { id: "disabled-provider", name: "已停用来源", enabled: false }
    ],
    tools: JSON.parse(
      readFileSync("src-tauri/node/assistant-tools/catalog.json", "utf8")
    ),
    softwareSkills: [{ id: "shared-skill", name: "软件周报", disabled: true }],
    builtinSkills: [
      { id: "builtin:skill-creator", name: "skill-creator", builtin: true }
    ]
  }),
  context: async () => ({
    contextWindow: 128000,
    pendingTokens: 100,
    summaryTokens: 0,
    promptReserve: 1000,
    summary: "",
    sharedMemory: { text: publicMemoryText }
  }),
  publicMemory: async () => ({ text: publicMemoryText }),
  savePublicMemory: async (text, previous) => {
    calls.push(["memory", { text, previous }])
    if (previous !== publicMemoryText)
      throw new Error("公共记忆已在其他窗口更新")
    publicMemoryText = text
    return { text }
  },
  compress: async (threadId) => {
    calls.push(["compress", threadId])
    return {
      ...baseTask,
      status: "thinking",
      operation: "compress",
      threadId,
      runId: "compress-run"
    }
  },
  onEvent: (callback) =>
    deferListener
      ? new Promise((resolve) => {
          deferListener.finish = () => {
            listeners.add(callback)
            resolve(() => listeners.delete(callback))
          }
        })
      : Promise.resolve(
          (listeners.add(callback), () => listeners.delete(callback))
        ),
  getState: async () => ({
    ...baseTask,
    surface: "desktop",
    replyAtPet: false
  }),
  desktopReady: async () => ({ visible: false }),
  desktopResize: async (height, menuOpen) =>
    calls.push(["desktop-resize", { height, menuOpen }]),
  desktopClose: async () => calls.push(["desktop-close"]),
  desktopSend: async (message, images) => {
    calls.push(["desktop-send", { message, images }])
    return {
      ...baseTask,
      runId: "desktop-run",
      surface: "desktop",
      replyAtPet: false,
      status: "thinking",
      message,
      text: ""
    }
  },
  desktopDrag: async () => calls.push(["desktop-drag"]),
  saveSkill: async ({ id, name, description, instructions }) => {
    calls.push(["skill-write", { id, instructions }])
    return { id, name, description }
  },
  onDesktopOpen: async (callback) => {
    desktopOpenListeners.add(callback)
    return () => desktopOpenListeners.delete(callback)
  },
  bootstrap: async () => ({
    threads: { threads: [...threads], hasMore: false },
    state: { ...baseTask },
    softwareSkills: [{ id: "shared-skill", name: "软件周报", disabled: true }],
    builtinSkills: [
      { id: "builtin:skill-creator", name: "skill-creator", builtin: true }
    ],
    settings: {
      targetId: "codex-provider",
      model: "agent-model",
      protocol: "auto"
    }
  }),
  messages: async (id) => {
    if (delayedMessages)
      return new Promise((resolve) => messageResolvers.set(id, resolve))
    return { messages: id === "t1" ? history : [], hasMore: false }
  },
  listThreads: async (_, workspaceId) => ({
    threads:
      workspaceId === undefined
        ? [...threads]
        : threads
            .filter(
              (thread) => (thread.metadata?.workspaceId ?? null) === workspaceId
            )
            .slice(0, 1),
    hasMore: false
  }),
  createThread: async () => ({
    id: `t${++threadCounter}`,
    title: "新对话",
    updatedAt: "2026-11-13T00:00:00Z"
  }),
  deleteThread: async (id) => calls.push(["delete", id]),
  send: async (payload) => {
    calls.push(["send", payload])
    const createdThread = payload.threadId
      ? undefined
      : {
          id: `t${++threadCounter}`,
          title: payload.message,
          updatedAt: new Date().toISOString(),
          metadata: {
            workspaceId: payload.workspaceMode ? payload.workspaceId : null
          }
        }
    if (createdThread) threads.unshift(createdThread)
    const task = {
      ...baseTask,
      threadId: payload.threadId || createdThread.id,
      runId: "new-run",
      status: "thinking",
      message: payload.message,
      text: "",
      tools: []
    }
    emit({ type: "state", state: task })
    emit({ type: "text-delta", runId: task.runId, text: "先到达的回复" })
    return { ...task, text: "", createdThread }
  },
  cancel: async (runId) => {
    calls.push(["cancel", runId])
    emit({ type: "state", state: { ...baseTask, runId, status: "cancelled" } })
  },
  onEditorRequest: async (callback) => {
    editorListeners.add(callback)
    return () => editorListeners.delete(callback)
  },
  editorPending: async () => pendingEditors,
  editorClaim: async (payload) => {
    if (claimed.has(payload.id) || payload.runId === "cancelled") return false
    claimed.add(payload.id)
    return true
  },
  editorResult: async (payload) => replies.push(payload)
}
const settingsApi = {
  saveSettings: async (patch) => calls.push(["settings", patch])
}
const appApi = {
  bootstrapQuickSwitch: async () => ({
    appSettings: {
      agents: {
        assistant: {
          enabled: true,
          targetId: "codex-provider",
          model: "agent-model",
          protocol: "auto"
        }
      }
    }
  }),
  openToolWindow: async (payload) => calls.push(["window", payload]),
  showMainPanel: async (payload) => calls.push(["main", payload]),
  onStateChangedReady: async (callback) => {
    settingsListeners.add(callback)
    return () => settingsListeners.delete(callback)
  }
}
// 用可控计时器验证快捷键输入框的失焦自动关闭，不等待真实一分钟。
const windowListeners = new Map()
const timers = new Map()
let timerId = 0
globalThis.window = {
  innerWidth: 1000,
  innerHeight: 800,
  setTimeout: (callback, delay) => {
    const id = ++timerId
    timers.set(id, { callback, delay })
    return id
  },
  clearTimeout: (id) => timers.delete(id),
  addEventListener: (name, callback) => {
    const callbacks = windowListeners.get(name) || new Set()
    callbacks.add(callback)
    windowListeners.set(name, callbacks)
  },
  removeEventListener: (name, callback) =>
    windowListeners.get(name)?.delete(callback)
}
globalThis.localStorage = { getItem: () => null, setItem() {} }
globalThis.Document = class {
  activeElement = null

  focused = true

  listeners = new Map()

  hasFocus() {
    return this.focused
  }

  addEventListener(name, callback) {
    const callbacks = this.listeners.get(name) || new Set()
    callbacks.add(callback)
    this.listeners.set(name, callbacks)
  }

  removeEventListener(name, callback) {
    this.listeners.get(name)?.delete(callback)
  }
}
globalThis.document = new Document()
globalThis.ResizeObserver = class {
  observe() {}
  disconnect() {}
}
function host(type, text = "") {
  return {
    type,
    text,
    children: [],
    parent: null,
    props: {},
    style: {},
    value: "",
    scrollTop: 0,
    scrollHeight: 500,
    clientHeight: 200,
    addEventListener() {},
    removeEventListener() {},
    focus() {},
    setSelectionRange() {},
    scrollIntoView() {},
    getBoundingClientRect: () => ({ height: 128 }),
    setAttribute() {},
    removeAttribute() {},
    get options() {
      return this.children.filter((node) => node.type === "option")
    },
    getRootNode: () => document
  }
}
const renderer = vue.createRenderer({
  createElement: host,
  createText: (text) => host("#text", text),
  createComment: (text) => host("#comment", text),
  setText: (node, text) => {
    node.text = text
  },
  setElementText: (node, text) => {
    node.children = []
    node.text = text
  },
  parentNode: (node) => node.parent,
  nextSibling: (node) =>
    node.parent?.children[node.parent.children.indexOf(node) + 1] || null,
  patchProp: (node, key, previous, value) => {
    node.props[key] = value
    if (key === "value") node.value = value
  },
  insert(node, parent, anchor) {
    if (node.parent)
      node.parent.children.splice(node.parent.children.indexOf(node), 1)
    node.parent = parent
    const index = anchor ? parent.children.indexOf(anchor) : -1
    if (index < 0) parent.children.push(node)
    else parent.children.splice(index, 0, node)
  },
  remove(node) {
    if (node.parent)
      node.parent.children.splice(node.parent.children.indexOf(node), 1)
    node.parent = null
  }
})
async function compile(filename) {
  const { descriptor, errors } = parse(readFileSync(filename, "utf8"), {
    filename
  })
  assert.deepEqual(errors, [])
  const script = compileScript(descriptor, {
    id: filename,
    genDefaultAs: "__component"
  })
  const template = compileTemplate({
    source: descriptor.template.content,
    filename,
    id: filename,
    compilerOptions: { bindingMetadata: script.bindings }
  })
  assert.deepEqual(template.errors, [])
  for (const style of descriptor.styles) {
    const result = await compileStyleAsync({
      source: style.content,
      filename,
      id: filename,
      scoped: style.scoped,
      preprocessLang: style.lang
    })
    assert.deepEqual(result.errors, [])
  }
  const module = { exports: {} }
  new Function(
    "require",
    "module",
    "exports",
    transformSync(
      `${script.content}\n${template.code}\n__component.render = render\nexport default __component`,
      { format: "cjs" }
    ).code
  )(
    function resolveModule(name) {
      if (name === "@/api/modules/quick-notes")
        return {
          quickNotesApi: {
            onAssistant: async () => () => {},
            invoke: async () => ({})
          }
        }
      if (name === "@/features/assistant/local-models") {
        const imported = { exports: {} }
        new Function(
          "require",
          "module",
          "exports",
          transformSync(
            readFileSync("src/features/assistant/local-models.js", "utf8"),
            { format: "cjs" }
          ).code
        )(resolveModule, imported, imported.exports)
        return imported.exports
      }
      if (markdownModules[name]) return markdownModules[name]
      if (realComponents.has(name))
        return { default: realComponents.get(name), __esModule: true }
      if (name === "@/api")
        return {
          assistantApi,
          settingsApi,
          appApi,
          systemApi: {
            openExternal: async (payload) => calls.push(["external", payload]),
            selectFiles: async () => ["D:/示例.pdf"]
          },
          skillApi: {
            getSkillContent: async () => ({ content: "软件技能正文" })
          },
          toolboxApi: {}
        }
      if (name === "@/api/modules/local-models")
        return {
          localModelsApi: {
            installed: async (capability) => {
              assert.equal(capability, "assistant")
              return { models: installedAssistantModels }
            }
          }
        }
      if (name === "@/api/request")
        return {
          subscribeReady: async (event, callback) => {
            localListeners.add(callback)
            return () => localListeners.delete(callback)
          }
        }
      if (name === "element-plus") {
        const stub = {
          setup:
            (_, { slots }) =>
            () =>
              vue.h("div", slots.default?.())
        }
        return {
          ElOption: stub,
          ElOptionGroup: stub,
          ElSelect: stub,
          ElCascader: {
            setup(_, { expose }) {
              expose({ togglePopperVisible() {} })
              return () => vue.h("div")
            }
          },
          ElDialog: stub,
          ElDrawer: {
            props: ["modelValue"],
            setup:
              (props, { slots }) =>
              () =>
                props.modelValue ? vue.h("aside", slots.default?.()) : null
          }
        }
      }
      if (name === "@/assets/nova-avatar.webp?url") return "/nova-avatar.webp"
      if (name.endsWith(".css") || name.startsWith("element-plus/")) return {}
      if (
        [
          "@/utils/formatters",
          "@/utils/shortcuts",
          "@/constants/reasoning-efforts",
          "@/features/assistant/attachments"
        ].includes(name)
      ) {
        const result = { exports: {} }
        new Function(
          "module",
          "exports",
          transformSync(
            readFileSync(name.replace("@/", "src/") + ".js", "utf8"),
            {
              format: "cjs"
            }
          ).code
        )(result, result.exports)
        return result.exports
      }
      if (name === "@/utils/message")
        return {
          createMessage: { error: (text) => calls.push(["error", text]) }
        }
      if (name === "@langchain/openai") return { ChatOpenAI: class {} }
      if (name === "langchain") return { createAgent() {}, tool() {} }
      if (name === "@tauri-apps/api/event")
        return { listen: async () => () => {} }
      if (name.endsWith(".vue"))
        return { __esModule: true, default: { render: () => vue.h("div") } }
      return require(name)
    },
    module,
    module.exports
  )
  return module.exports.default
}
function mount(component, props = {}) {
  const root = host("root")
  const vnode = vue.h(component, props)
  const errors = []
  vnode.appContext = { ...vue.createApp({})._context }
  vnode.appContext.config.errorHandler = (error) => errors.push(error)
  renderer.render(vnode, root)
  return {
    state: vnode.component.setupState,
    vnode,
    root,
    errors,
    unmount: () => renderer.render(null, root)
  }
}
async function tick() {
  for (let index = 0; index < 16; index++) {
    await Promise.resolve()
    await vue.nextTick()
  }
}
const Markdown = await compile("src/components/MarkdownContent.vue")
realComponents.set("@/components/MarkdownContent.vue", Markdown)
const MemoryPanel = await compile(
  "src/features/assistant/components/AssistantMemory.vue"
)
realComponents.set(
  "@/features/assistant/components/AssistantMemory.vue",
  MemoryPanel
)
const ModelSelect = await compile(
  "src/features/assistant/components/AssistantModelSelect.vue"
)
const Capabilities = await compile(
  "src/features/assistant/components/AssistantCapabilities.vue"
)
realComponents.set(
  "@/features/assistant/components/AssistantModelSelect.vue",
  ModelSelect
)
realComponents.set(
  "@/features/assistant/components/AssistantCapabilities.vue",
  Capabilities
)
realComponents.set(
  "@/features/assistant/components/AssistantImages.vue",
  await compile("src/features/assistant/components/AssistantImages.vue")
)
realComponents.set(
  "@/features/assistant/components/AssistantWorkspace.vue",
  await compile("src/features/assistant/components/AssistantWorkspace.vue")
)
const [Assistant, JsonEditor, AssistantExtension, DesktopInput] =
  await Promise.all([
    compile("src/features/assistant/index.vue"),
    compile("src/features/tools/jsonAgent/index.vue"),
    compile("src/features/settings/components/AssistantExtension.vue"),
    compile("src/features/assistant/components/DesktopInput.vue")
  ])
// 技能保存和工具开关只修改助手自己的对应配置。
const capabilitySettings = vue.reactive({
  skills: [],
  disabledTools: [],
  model: "preserved-model"
})
const capabilityView = mount(Capabilities, {
  settings: capabilitySettings,
  onChange: (value) => Object.assign(capabilitySettings, value)
})
await tick()
await capabilityView.state.toggleTool("set_pet_action", false)
assert.deepEqual(capabilitySettings.disabledTools, ["set_pet_action"])
await capabilityView.state.toggleTool("set_pet_action", true)
assert.deepEqual(capabilitySettings.disabledTools, [])
capabilityView.state.editSkill()
capabilityView.state.editing.name = "助手专属流程"
capabilityView.state.editing.instructions = "执行前读取配置，保留无关内容。"
await capabilityView.state.saveSkill()
assert.equal(capabilitySettings.skills.length, 1)
assert.equal(capabilitySettings.model, "preserved-model")
assert.equal(capabilityView.state.copySoftwareSkill, undefined)
assert.equal(
  calls.findLast((call) => call[0] === "skill-write")[1].instructions,
  "执行前读取配置，保留无关内容。"
)
assert.ok(capabilityView.state.listedSkills.some((skill) => skill.builtin))
const saveBeforeCapabilityCheck = settingsApi.saveSettings
settingsApi.saveSettings = async () => ({
  appSettings: { agents: { assistant: { model: "stale-model" } } }
})
await capabilityView.state.toggleTool("set_pet_action", false)
assert.equal(
  capabilitySettings.model,
  "preserved-model",
  "管理工具时保留当前模型"
)
settingsApi.saveSettings = saveBeforeCapabilityCheck
capabilityView.unmount()
calls.length = 0

const view = mount(Assistant, {
  providers: [
    {
      id: "codex-provider",
      cli: "codex",
      name: "API",
      runtimeConfig: { mainModel: "agent-model" }
    },
    {
      id: "claude-provider",
      cli: "claude",
      name: "Claude",
      runtimeConfig: { mainModel: "claude-model" }
    },
    {
      id: "hidden-provider",
      cli: "codex",
      name: "已停用 Provider",
      enabled: false
    }
  ],
  codexAccounts: [{ id: "hidden-account", disabled: true }]
})
await tick()
assert.equal(view.state.initialized, true)
assert.equal(view.state.threadId, "t1")
// 模拟主应用 80% 缩放，确保拖动时分隔线跟随指针并遵守宽度限制。
view.state.assistantWidth = 944
view.state.assistantLayoutWidth = 1180
await tick()
const sidebarNodes = [view.root]
for (const node of sidebarNodes) sidebarNodes.push(...node.children)
const sidebarDivider = sidebarNodes.find(
  (node) => node.props["aria-label"] === "调整侧栏宽度"
)
assert.equal(sidebarDivider.props["aria-valuenow"], 320)
const drag = {
  button: 0,
  pointerId: 1,
  clientX: 256,
  preventDefault() {},
  currentTarget: { setPointerCapture: (id) => assert.equal(id, 1) }
}
sidebarDivider.props.onPointerdown(drag)
sidebarDivider.props.onPointermove({ ...drag, clientX: 320 })
assert.equal(view.state.visibleSidebarWidth, 400)
sidebarDivider.props.onPointermove({ ...drag, clientX: 900 })
assert.equal(view.state.visibleSidebarWidth, 480)
sidebarDivider.props.onLostpointercapture(drag)
sidebarDivider.props.onPointermove({ ...drag, clientX: 100 })
assert.equal(view.state.visibleSidebarWidth, 480)
sidebarDivider.props.onKeydown({ key: "Home", preventDefault() {} })
assert.equal(view.state.visibleSidebarWidth, 224)
view.state.sidebarWidth = 320
assert.equal(view.state.visibleMessages.length, 3, "同名指令的旧轮次不能被隐藏")
// 从真实挂载的消息卡片读取提示，验证位置和数量。
function modelSwitchNotices() {
  const nodes = [view.root]
  for (const node of nodes) nodes.push(...node.children)
  return nodes
    .filter((node) => node.props.class === "assistant-model-switch")
    .map((node) => {
      assert.equal(node.parent.children[0], node, "提示位于用户消息正文上方")
      assert.ok(node.parent.props.class.includes("assistant-message-user"))
      return node.children[0].text
    })
}
assert.deepEqual(modelSwitchNotices(), [
  "模型已切换 · API / old-model → API / agent-model"
])
const historicalFailure = view.state.displayMessages.find(
  (message) => message.id === "earlier-answer"
)
assert.equal(historicalFailure.status, "failed")
assert.equal(historicalFailure.statusLabel, "执行失败")
assert.equal(historicalFailure.error, "上游返回 HTTP 502（Bad Gateway）")
assert.equal(historicalFailure.text, "上一次回答", "历史错误保留已生成的正文")
const historicalExecution = sidebarNodes.find(
  (node) => node.props.class === "assistant-execution"
)
assert.equal(historicalExecution.props.open, false, "旧会话的执行过程默认折叠")
assert.match(
  historicalExecution.children
    .find((node) => node.type === "details")
    .children.find((node) => node.type === "pre").text,
  /报告\.md/,
  "重载会话后仍能展开工具结果"
)
assert.equal(
  view.state.visibleMessages[0].images[0].dataUrl,
  "data:image/png;base64,iVBORw0KGgo=",
  "重新加载历史时恢复 Mastra file part 中的图片"
)
view.state.draft = "打开 @软件 JSON 工具"
const cursor = "打开 @软件".length
const input = {
  value: view.state.draft,
  selectionStart: cursor,
  selectionEnd: cursor
}
view.state.updateSkillMention({ currentTarget: input })
assert.deepEqual(
  view.state.matchingSkills.map((skill) => skill.name),
  ["软件周报"]
)
await view.state.selectSkill(view.state.matchingSkills[0])
assert.equal(view.state.draft, "打开 「@软件周报」 JSON 工具")
view.state.draft = `请${view.state.draft}`
assert.equal(view.state.skillTokens[0].start, "请打开 ".length)
view.state.draft = view.state.draft.slice(1)
view.state.draft = view.state.draft.replace(" JSON", "JSON")
async function mentionBuiltin() {
  view.state.draft += "@skill"
  view.state.updateSkillMention({
    currentTarget: {
      value: view.state.draft,
      selectionStart: view.state.draft.length,
      selectionEnd: view.state.draft.length
    }
  })
  await view.state.selectSkill(view.state.matchingSkills[0])
}
// 已有标签旁继续引用 Skill，部分选中标签后删除也要移除整个引用。
view.state.draft += " "
await mentionBuiltin()
assert.deepEqual(
  view.state.skillTokens.map((token) => token.text),
  ["「@软件周报」", "「@skill-creator」"]
)
const builtinStart = view.state.skillTokens[1].start
let prevented = false
view.state.handleKeydown({
  key: "Delete",
  currentTarget: {
    selectionStart: builtinStart + 2,
    selectionEnd: builtinStart + 4
  },
  preventDefault() {
    prevented = true
  }
})
await tick()
assert.equal(prevented, true)
assert.equal(view.state.skillTokens.length, 1)
assert.equal(view.state.draft, "打开 「@软件周报」JSON 工具 ")
await mentionBuiltin()
assert.equal(view.state.activeMention, null)
assert.equal(view.state.canSend, true)
await view.state.sendMessage()
await tick()
assert.deepEqual(calls.findLast((call) => call[0] === "send")[1], {
  threadId: "t1",
  message: "打开 JSON 工具",
  images: [],
  skills: [
    { source: "software", id: "shared-skill" },
    { source: "assistant", id: "builtin:skill-creator" }
  ]
})
assert.deepEqual(view.state.skillTokens, [])
assert.equal(
  calls.some((call) => call[0] === "settings"),
  false,
  "发送读取已保存模型，不修改设置"
)
assert.equal(
  view.state.task.text,
  "先到达的回复",
  "IPC 初始回包不能覆盖流式事件"
)
// 连续输出、工具状态变化和结束回读都不能打断向上查看历史。
const messageViewport = sidebarNodes.find(
  (node) => node.props.class === "assistant-messages"
)
const scrollingTask = { ...view.state.task }
messageViewport.scrollTop = 120
messageViewport.props.onScroll({ currentTarget: messageViewport })
messageViewport.scrollHeight = 760
emit({ type: "text-delta", runId: scrollingTask.runId, text: "追加片段" })
await tick()
assert.equal(messageViewport.scrollTop, 120)
const runningTool = {
  id: "live-tool",
  name: "assistant_workspace_files",
  status: "running"
}
emit({
  type: "state",
  state: { ...scrollingTask, status: "working", tools: [runningTool] }
})
await tick()
const toolNodes = [view.root]
for (const node of toolNodes) toolNodes.push(...node.children)
const ongoingExecution = toolNodes.findLast(
  (node) => node.props.class === "assistant-execution"
)
assert.equal(ongoingExecution.props.open, true, "工具运行时展开执行过程")
emit({
  type: "state",
  state: {
    ...scrollingTask,
    status: "completed",
    tools: [
      { ...runningTool, status: "completed", output: { saved: "报告.md" } }
    ]
  }
})
await tick()
assert.equal(ongoingExecution.props.open, false, "结束后自动折叠执行过程")
assert.equal(messageViewport.scrollTop, 120, "回复结束回读历史时保留滚动位置")
emit({ type: "state", state: scrollingTask })
await tick()
messageViewport.scrollTop =
  messageViewport.scrollHeight - messageViewport.clientHeight
messageViewport.props.onScroll({ currentTarget: messageViewport })
messageViewport.scrollHeight = 910
emit({ type: "text-delta", runId: scrollingTask.runId, text: "恢复跟随" })
await tick()
assert.equal(messageViewport.scrollTop, 910)
assert.equal(view.state.busy, true)
// 等待答复时可准备下一条，模型和档位在实际发送时才保存。
view.state.task = { ...view.state.task, status: "thinking" }
await tick()
const composerNodes = [view.root]
for (const node of composerNodes) composerNodes.push(...node.children)
const attachButton = composerNodes.find(
  (node) => node.props["aria-label"] === "添加文件"
)
assert.equal(attachButton.props.disabled, false)
await attachButton.props.onClick()
assert.equal(view.state.activeAttachments[0].name, "示例.pdf")
const reasoningSlider = composerNodes.find(
  (node) => node.props.class === "assistant-reasoning-range"
)
assert.ok(reasoningSlider)
assert.equal(Boolean(reasoningSlider.props.disabled), false)
assert.deepEqual(reasoningSlider.parent.children, [reasoningSlider])
reasoningSlider.props.onInput({ target: { value: "2" } })
assert.equal(view.state.composerSettings.reasoningEffort, "high")
const pendingVnodes = [view.vnode.component.subTree]
let composerModel
for (const vnode of pendingVnodes) {
  if (vnode.type === ModelSelect) {
    composerModel = vnode.component
    break
  }
  if (Array.isArray(vnode.children)) pendingVnodes.push(...vnode.children)
}
assert.ok(composerModel)
assert.equal(composerModel.props.disabled, false)
assert.deepEqual(
  composerModel.setupState.modelGroups.map((group) => group.value),
  ["local", "codex-provider", "claude-provider"],
  "聊天模型选择器隐藏停用的服务商和账号"
)
await composerModel.setupState.selectModel(["claude-provider", "claude-model"])
await tick()
reasoningSlider.props.onInput({ target: { value: "2" } })
assert.equal(view.state.composerSettings.model, "claude-model")
assert.equal(view.state.settings.model, "agent-model")
assert.deepEqual(
  modelSwitchNotices(),
  ["模型已切换 · API / old-model → API / agent-model"],
  "只切换输入区选项时不增加记录"
)
assert.equal(
  calls.some(([name]) => name === "settings"),
  false
)
view.state.draft = "@软件"
view.state.updateSkillMention({
  currentTarget: { value: "@软件", selectionStart: 3, selectionEnd: 3 }
})
await view.state.selectSkill(view.state.matchingSkills[0])
assert.equal(view.state.skillTokens[0].text, "「@软件周报」")
view.state.quickNoteMode = true
await tick()
const noteModeNodes = [view.root]
for (const node of noteModeNodes) noteModeNodes.push(...node.children)
assert.ok(
  !noteModeNodes.some((node) => node.props.class?.includes("assistant-stop"))
)
assert.ok(
  noteModeNodes.some((node) => node.props.class?.includes("assistant-send"))
)
view.state.quickNoteMode = false
view.state.draft = "下一条"
assert.equal(view.state.canSend, false)
await view.state.stop()
await tick()
assert.equal(view.state.busy, false)
assert.equal(calls.find((call) => call[0] === "cancel")[1], "new-run")
const saveBeforeQueuedSend = settingsApi.saveSettings
let finishQueuedSave
settingsApi.saveSettings = async (patch) => {
  await saveBeforeQueuedSend(patch)
  await new Promise((resolve) => {
    finishQueuedSave = resolve
  })
}
const queuedSend = view.state.sendMessage()
await tick()
assert.equal(calls.at(-1)[0], "settings", "配置保存之后才发出下一轮请求")
view.state.selectReasoning(1)
view.state.draft = "再下一条"
finishQueuedSave()
await queuedSend
settingsApi.saveSettings = saveBeforeQueuedSend
assert.deepEqual(calls.at(-2), [
  "settings",
  {
    agents: {
      assistant: {
        targetId: "claude-provider",
        model: "claude-model",
        protocol: "auto",
        reasoningEffort: "high"
      }
    }
  }
])
assert.match(calls.at(-1)[1].message, /下一条.*工作区附件.*示例\.pdf/s)
assert.equal(view.state.draft, "再下一条")
assert.equal(view.state.settings.reasoningEffort, "high")
assert.equal(view.state.composerSettings.reasoningEffort, "medium")
assert.equal(view.state.settings.model, "claude-model")
emit({
  type: "state",
  state: {
    ...view.state.task,
    status: "thinking",
    modelSwitch: {
      from: { model: "agent-model", targetId: "codex-provider" },
      to: { model: "claude-model", targetId: "claude-provider" }
    }
  }
})
await tick()
assert.deepEqual(modelSwitchNotices(), [
  "模型已切换 · API / old-model → API / agent-model",
  "模型已切换 · API / agent-model → Claude / claude-model"
])
assert.equal(
  view.state.formatModelSwitch({
    from: {
      model: "agent-model",
      targetId: "removed-provider",
      providerName: "旧 Provider"
    },
    to: { model: "agent-model", targetId: "local" }
  }),
  "模型已切换 · 旧 Provider / agent-model → 本地模型 / agent-model",
  "来源删除后仍显示发送时的名称"
)
view.state.selectReasoning(2)
assert.equal(view.state.pendingModel, null)
await view.state.stop()
await tick()
view.state.settings.targetId = "local"
view.state.settings.model = ""
view.state.draft = "本地模型"
await tick()
assert.equal(view.state.canSend, false, "尚未选择模型时禁止发送")
// 本地来源和 Provider 一样进入实际发送、压缩流程，不再被占位判断拦截。
view.state.settings.model = "qwen3.5-0.8b"
view.state.draft = "本地模型你好"
await tick()
assert.equal(view.state.canSend, true, "选中本地模型后应允许主面板发送")
await view.state.sendMessage()
assert.deepEqual(calls.findLast((call) => call[0] === "send")[1], {
  threadId: "t1",
  message: "本地模型你好",
  images: []
})
assert.equal(view.state.errorMessage, "")
await view.state.stop()
await tick()
await view.state.compressContext()
assert.deepEqual(calls.at(-1), ["compress", "t1"], "本地模型应能发起上下文压缩")
await view.state.stop()
await tick()
for (const callback of settingsListeners)
  callback({
    appSettings: {
      agents: {
        assistant: {
          enabled: true,
          targetId: "claude-provider",
          model: "claude-model",
          protocol: "messages"
        }
      }
    }
  })
await tick()
assert.equal(
  view.state.settings.model,
  "claude-model",
  "设置保存后同步当前模型"
)
await view.state.openSettings()
assert.deepEqual(calls.at(-1), ["main", { toolId: "assistant-settings" }])
await view.state.openWindow()
assert.deepEqual(calls.at(-1), ["window", { toolId: "assistant" }])
await view.state.openMainPanel()
assert.deepEqual(calls.at(-1), ["main", { toolId: "assistant" }])
await view.state.openJsonEditor()
assert.deepEqual(calls.at(-1), ["window", { toolId: "json-agent" }])

const previousSettingsListeners = new Set(settingsListeners)
const desktop = mount(DesktopInput)
await tick()
const desktopSettingsListeners = [...settingsListeners].filter(
  (callback) => !previousSettingsListeners.has(callback)
)
assert.equal(desktop.state.visible, false)
const idleTimer = () =>
  [...timers.entries()].find(([, timer]) => timer.delay === 30_000)
const openDesktop = async () => {
  await Promise.all([...desktopOpenListeners].map((callback) => callback()))
  await tick()
}
const focusDesktop = (focused) => {
  document.focused = focused
  for (const callback of windowListeners.get(focused ? "focus" : "blur") || [])
    callback()
}
const expireIdle = async () => {
  const timer = idleTimer()
  assert.ok(timer, "输入框失焦时应有三十秒计时器")
  timers.delete(timer[0])
  timer[1].callback()
  await tick()
}
document.focused = false
await openDesktop()
assert.equal(desktop.state.visible, true)
// 快捷问答展开两列并同步原生窗口高度，选中的模型用于随后的提问。
const desktopModelNodes = () => {
  const nodes = [desktop.root]
  for (const node of nodes) nodes.push(...node.children)
  return nodes
}
const desktopPicker = desktopModelNodes().find(
  (node) =>
    node.type === "details" &&
    node.props.class?.includes("assistant-chat-picker-compact")
)
assert.ok(desktopPicker)
desktopPicker.children[0].props.onClick({})
desktopPicker.open = true
desktopPicker.props.onToggle({ currentTarget: desktopPicker })
await tick()
assert.deepEqual(calls.at(-1), [
  "desktop-resize",
  { height: 128, menuOpen: true }
])
const desktopSources = desktopModelNodes().find(
  (node) => node.props.class === "assistant-chat-sources"
)
assert.ok(
  !desktopSources.children.some((node) =>
    node.props.title?.includes("已停用来源")
  )
)
desktopSources.children
  .find((node) => node.props.title?.startsWith("Claude"))
  .props.onClick()
await tick()
const desktopModel = desktopModelNodes().find(
  (node) => node.props.title === "claude-model"
)
await desktopModel.props.onClick()
assert.equal(desktop.state.settings.targetId, "claude-provider")
assert.equal(desktop.state.settings.model, "claude-model")
assert.equal(desktopPicker.open, false)
desktopPicker.props.onToggle({ currentTarget: desktopPicker })
await tick()
assert.deepEqual(calls.at(-1), [
  "desktop-resize",
  { height: 128, menuOpen: false }
])
desktop.state.draft = "尚未发送的草稿"
desktop.state.images = [{ id: "draft-image" }]
const originalTask = desktop.state.task
await expireIdle()
assert.equal(desktop.state.visible, false)
assert.deepEqual(calls.at(-1), ["desktop-close"])
assert.equal(desktop.state.draft, "尚未发送的草稿")
assert.deepEqual(desktop.state.images, [{ id: "draft-image" }])
assert.equal(desktop.state.task, originalTask, "收起窗口不应取消已有任务")

await openDesktop()
assert.equal(desktop.state.visible, true)
const beforeReopen = idleTimer()[0]
await openDesktop()
assert.ok(!timers.has(beforeReopen), "再次唤出应重置原有计时")
assert.ok(idleTimer())
focusDesktop(true)
assert.equal(idleTimer(), undefined, "聚焦后应取消自动关闭")
focusDesktop(false)
assert.ok(idleTimer(), "再次失焦应重新计算三十秒")
for (const callback of document.listeners.get("focusin") || []) callback()
assert.ok(idleTimer(), "窗口仍失焦时，内部焦点变化不应取消计时")
document.focused = true
for (const callback of document.listeners.get("focusin") || []) callback()
assert.equal(idleTimer(), undefined, "窗口聚焦后内部焦点事件应清理计时")
focusDesktop(false)
// 到点前重新聚焦，即使焦点事件尚未派发，也不能误关。
document.focused = true
await expireIdle()
assert.equal(desktop.state.visible, true)
desktop.state.images = []
desktop.state.settings.targetId = "local"
desktop.state.settings.model = ""
desktop.state.draft = "你好"
const desktopSendsBefore = calls.filter(
  (call) => call[0] === "desktop-send"
).length
await desktop.state.send()
assert.equal(
  calls.filter((call) => call[0] === "desktop-send").length,
  desktopSendsBefore
)
assert.match(desktop.state.error, /选择助手模型/)
desktop.state.settings.model = "qwen3.5-0.8b"
await desktop.state.send()
assert.deepEqual(calls.findLast((call) => call[0] === "desktop-send")[1], {
  message: "你好",
  images: []
})
assert.equal(
  desktop.state.error,
  "",
  "选中本地模型后不应再提示待添加或要求选择 Provider"
)
assert.equal(desktop.state.visible, true, "发送不应自动收起窗口")
assert.equal(desktop.state.draft, "")
assert.equal(desktop.state.task.status, "thinking")
desktop.state.task = {
  ...desktop.state.task,
  status: "completed",
  surface: "desktop",
  replyAtPet: false
}
desktop.state.draft = "正在编辑的另一条消息"
await desktop.state.submitChat("按隔周轮换设置大小周")
assert.deepEqual(calls.findLast(([name]) => name === "desktop-send")[1], {
  message: "按隔周轮换设置大小周",
  images: []
})
assert.equal(desktop.state.draft, "正在编辑的另一条消息")
desktop.state.draft = "回复期间的新草稿"
focusDesktop(false)
const cancels = calls.filter(([name]) => name === "cancel").length
await expireIdle()
assert.equal(desktop.state.visible, false)
assert.equal(desktop.state.draft, "回复期间的新草稿")
assert.equal(desktop.state.task.status, "thinking")
assert.equal(calls.filter(([name]) => name === "cancel").length, cancels)
await openDesktop()
await desktop.state.close()
assert.equal(idleTimer(), undefined, "手动关闭应清理计时")
await openDesktop()
for (const callback of desktopSettingsListeners)
  callback({
    appSettings: { agents: { assistant: { enabled: false } } }
  })
assert.equal(desktop.state.visible, false)
assert.equal(idleTimer(), undefined, "禁用助手应清理计时")
for (const callback of desktopSettingsListeners)
  callback(await appApi.bootstrapQuickSwitch())
await openDesktop()
assert.ok(idleTimer())
desktop.unmount()
document.focused = true
assert.equal(desktopOpenListeners.size, 0)
assert.equal(idleTimer(), undefined, "卸载应清理计时")
assert.equal(windowListeners.get("focus")?.size || 0, 0)
assert.equal(
  windowListeners.get("blur")?.size || 0,
  1,
  "目录树仍监听窗口失焦以结束拖拽"
)
assert.equal(document.listeners.get("focusin")?.size || 0, 0)

const modelErrors = []
const modelView = mount(ModelSelect, {
  onError: (value) => modelErrors.push(value),
  settings: view.state.settings,
  providers: [
    {
      id: "codex-provider",
      cli: "codex",
      name: "API",
      runtimeConfig: { mainModel: "agent-model" }
    },
    {
      id: "claude-provider",
      cli: "claude",
      name: "Claude",
      runtimeConfig: { mainModel: "claude-model" }
    },
    {
      id: "disabled-provider",
      cli: "codex",
      name: "已停用 Provider",
      enabled: false,
      runtimeConfig: { mainModel: "disabled-model" }
    }
  ],
  codexAccounts: [
    { id: "usable", accountId: "可用账号", modelNames: ["account-model"] },
    {
      id: "disabled",
      accountId: "已停用账号",
      disabled: true,
      modelNames: ["hidden-model"]
    }
  ],
  runtimeModels: [
    "agent-model",
    "claude-new",
    "not-saved",
    "late-model",
    "saved-model"
  ].map((name) => ({ providerId: "claude-provider", name })),
  onChange: (value) => {
    view.state.settings = value
    modelView.vnode.component.props.settings = value
  }
})
// 一级只接收可用来源，每个来源的模型作为二级节点传给级联组件。
const modelNodes = [modelView.root]
for (const node of modelNodes) modelNodes.push(...node.children)
const modelField = modelNodes.find(
  (node) => node.props.class === "assistant-model-field"
)
assert.equal(modelField.props.filterable, undefined, "级联触发器不可编辑")
assert.deepEqual(
  modelField.props.options.map((group) => group.value),
  ["local", "codex-provider", "claude-provider", "account:usable"]
)
assert.deepEqual(
  modelField.props.options.find((group) => group.value === "account:usable")
    .children,
  [{ value: "account-model", label: "account-model" }]
)
const callsBeforeExpand = calls.length
await modelField.props["onUpdate:modelValue"](["claude-provider"])
assert.equal(calls.length, callsBeforeExpand, "展开来源不能保存配置")
assert.deepEqual(
  modelField.props.options
    .filter((group) =>
      group.children.some((model) => model.value === "agent-model")
    )
    .map((group) => group.value),
  ["codex-provider", "claude-provider"]
)
const activeModelSettings = view.state.settings
modelView.vnode.component.props.settings = {
  ...activeModelSettings,
  targetId: "disabled-provider",
  model: "disabled-model"
}
assert.equal(modelView.state.selectedModel, undefined)
await modelView.state.selectModel(["disabled-provider", "custom-model"])
assert.equal(view.state.settings, activeModelSettings)
modelView.vnode.component.props.settings = {
  ...activeModelSettings,
  targetId: "claude-provider",
  model: "custom-model"
}
assert.equal(
  modelView.state.selectedModel,
  undefined,
  "旧的自定义模型不加入目录"
)
await tick()
assert.equal(
  modelField.props.placeholder,
  "custom-model",
  "已保存的模型名称仍然显示"
)
await modelView.state.selectModel(["claude-provider", "another-custom-model"])
assert.equal(calls.length, callsBeforeExpand, "不能保存目录外的模型")
modelView.vnode.component.props.settings = activeModelSettings
// 同 Provider 的模型保留协议，跨 Provider 切换同时保存来源和自动协议。
await modelView.state.selectModel(["claude-provider", "claude-new"])
assert.deepEqual(calls.at(-1), [
  "settings",
  { agents: { assistant: { model: "claude-new" } } }
])
assert.equal(view.state.settings.model, "claude-new")
assert.equal(view.state.settings.targetId, "claude-provider")
assert.equal(view.state.settings.protocol, "messages")
const originalSaveSettings = settingsApi.saveSettings
settingsApi.saveSettings = async () => {
  throw new Error("模型保存失败")
}
await modelView.state.selectModel(["claude-provider", "not-saved"])
assert.equal(view.state.settings.model, "claude-new")
assert.equal(modelErrors.at(-1), "模型保存失败")
settingsApi.saveSettings = originalSaveSettings
await modelField.props["onUpdate:modelValue"](["codex-provider", "agent-model"])
assert.deepEqual(calls.at(-1), [
  "settings",
  {
    agents: {
      assistant: {
        targetId: "codex-provider",
        model: "agent-model",
        protocol: "auto"
      }
    }
  }
])
assert.equal(view.state.settings.targetId, "codex-provider")
assert.equal(view.state.settings.protocol, "auto")
view.state.settings.targetId = "local"
await modelView.state.selectModel(["claude-provider", "claude-model"])
assert.equal(
  view.state.settings.targetId,
  "claude-provider",
  "可直接从本地占位切换到 Provider"
)

// 保存回包晚于其他窗口的修改时，不能覆盖较新的模型和无关设置。
let finishModelSave
settingsApi.saveSettings = () =>
  new Promise((resolve) => {
    finishModelSave = resolve
  })
const staleSelection = modelView.state.selectModel([
  "claude-provider",
  "late-model"
])
view.state.settings = { ...view.state.settings, model: "other-window-model" }
modelView.vnode.component.props.settings = view.state.settings
finishModelSave({
  appSettings: { agents: { assistant: { model: "late-model" } } }
})
await staleSelection
assert.equal(view.state.settings.model, "other-window-model")
const mergedSelection = modelView.state.selectModel([
  "claude-provider",
  "saved-model"
])
view.state.settings = { ...view.state.settings, sharedMemoryEnabled: false }
modelView.vnode.component.props.settings = view.state.settings
finishModelSave({
  appSettings: {
    agents: { assistant: { model: "saved-model", sharedMemoryEnabled: true } }
  }
})
await mergedSelection
assert.equal(view.state.settings.model, "saved-model")
assert.equal(view.state.settings.sharedMemoryEnabled, false)
settingsApi.saveSettings = originalSaveSettings

const copiedTexts = []
Object.defineProperty(globalThis, "navigator", {
  configurable: true,
  value: { clipboard: { writeText: async (text) => copiedTexts.push(text) } }
})
const answer = view.state.displayMessages.find(
  (message) => message.role === "assistant" && message.text
)
await view.state.copyMessage(answer)
assert.equal(copiedTexts.at(-1), answer.text)
assert.equal(view.state.copiedMessageId, answer.id)
const userMessage = view.state.displayMessages.find(
  (message) => message.role === "user"
)
await view.state.copyMessage(userMessage)
assert.equal(
  copiedTexts.at(-1),
  userMessage.text,
  "用户消息与助手回复共用一键复制"
)
await view.state.selectThread("t1")
assert.equal(view.state.sidebarOpen, true, "选择历史会话后保留侧栏")
await view.state.selectThread("t2")
assert.deepEqual(modelSwitchNotices(), [], "其他会话不展示本会话的切换记录")
await view.state.selectThread("t1")
assert.deepEqual(modelSwitchNotices(), [
  "模型已切换 · API / old-model → API / agent-model"
])
modelView.unmount()
view.state.draft = "请检查附件"
await view.state.attachFiles()
assert.equal(view.state.draft, "请检查附件")
assert.equal(view.state.activeAttachments[0].name, "示例.pdf")
assert.deepEqual(calls.findLast((call) => call[0] === "attach")[1], {
  paths: ["D:/示例.pdf"],
  workspaceId: "default"
})
delayedMessages = true
const first = view.state.selectThread("t2")
const latest = view.state.selectThread("t1")
messageResolvers.get("t1")({ messages: history, hasMore: false })
await latest
messageResolvers.get("t2")({ messages: [], hasMore: false })
await first
assert.equal(view.state.messages.length, 4, "过期历史请求不能覆盖当前会话")
delayedMessages = false
view.unmount()
assert.equal(listeners.size, 0)
assert.equal(localListeners.size, 0)
assert.equal(settingsListeners.size, 0)
assert.deepEqual(view.errors, [])

// Markdown 真实解析，覆盖代码、表格、链接及原始 HTML/危险协议。
const markdown = mount(Markdown, {
  text: "**加粗**\n\n```js\nconst x = 1\n```\n\n| A | B |\n| - | - |\n| 1 | 2 |\n\n<script>alert(1)</script>\n\n[危险](javascript:alert(1))"
})
await tick()
assert.match(
  markdown.root.children[0].props.innerHTML,
  /<strong>加粗<\/strong>/
)
assert.match(markdown.root.children[0].props.innerHTML, /<table>/)
assert.match(markdown.root.children[0].props.innerHTML, /<pre><code/)
assert.ok(!markdown.root.children[0].props.innerHTML.includes("<script>"))
assert.ok(
  !markdown.root.children[0].props.innerHTML.includes('href="javascript:')
)
markdown.unmount()
let localCompressionEvents = 0
const memoryPanel = mount(MemoryPanel, {
  threadId: "t1",
  settings: { targetId: "local", model: "qwen3.5-0.8b" },
  onCompress: () => {
    localCompressionEvents += 1
  }
})
await tick()
const memoryNodes = [memoryPanel.root]
for (const node of memoryNodes) memoryNodes.push(...node.children)
const localCompressButton = memoryNodes.find(
  (node) => node.type === "button" && node.text.trim() === "立即压缩"
)
assert.ok(localCompressButton)
assert.equal(
  localCompressButton.props.disabled,
  false,
  "本地模型的压缩按钮应可用"
)
localCompressButton.props.onClick()
assert.equal(localCompressionEvents, 1)
memoryPanel.state.draft = "用户偏好简体中文"
await memoryPanel.state.save(memoryPanel.state.draft)
assert.equal(publicMemoryText, "用户偏好简体中文")
memoryPanel.state.draft = "尚未保存"
await memoryPanel.state.load()
assert.equal(memoryPanel.state.draft, "尚未保存", "上下文刷新保留公共记忆草稿")
publicMemoryText = "其他窗口刚更新"
await memoryPanel.state.save("不应覆盖")
assert.equal(publicMemoryText, "其他窗口刚更新")
assert.match(memoryPanel.state.error, /其他窗口/)
await memoryPanel.state.reloadMemory()
await memoryPanel.state.save("")
assert.equal(publicMemoryText, "")
memoryPanel.unmount()
assert.deepEqual(memoryPanel.errors, [])

// 配置组件只提交修改字段，Provider、协议和本地占位共用设置保存流程。
const savedPatches = []
const configModel = vue.reactive({
  enabled: true,
  targetId: "codex-provider",
  model: "agent-model",
  protocol: "auto"
})
const config = mount(AssistantExtension, {
  modelValue: configModel,
  providers: [
    {
      id: "codex-provider",
      cli: "codex",
      name: "API",
      runtimeConfig: { mainModel: "agent-model" }
    },
    {
      id: "claude-provider",
      cli: "claude",
      name: "Claude",
      runtimeConfig: { mainModel: "claude-model" }
    },
    { id: "disabled-provider", cli: "codex", name: "停用", enabled: false }
  ],
  openRequest: 1,
  onSave: (patch) => {
    savedPatches.push(patch)
    Object.assign(configModel, patch)
  }
})
await tick()
assert.equal(config.state.showConfig, true)
config.state.selectTarget("claude-provider")
await tick()
assert.deepEqual(savedPatches.at(-1), {
  targetId: "claude-provider",
  model: "claude-model",
  protocol: "auto"
})
assert.equal(config.state.protocolOptions.at(-1).id, "messages")
config.state.selectTarget("local")
await tick()
assert.equal(config.state.local, false, "没有已安装模型时不能切到本地来源")
installedAssistantModels = [
  { id: "qwen3.5-0.8b", name: "Qwen3.5-0.8B", contextWindow: 32768 }
]
for (const callback of localListeners) await callback()
await tick()
config.state.selectTarget("local")
await tick()
assert.equal(config.state.local, true)
assert.deepEqual(config.state.modelOptions, ["qwen3.5-0.8b"])
assert.deepEqual(savedPatches.at(-1), {
  targetId: "local",
  model: "qwen3.5-0.8b",
  protocol: "chat",
  contextWindow: 32768
})
// 对话入口也只接受已安装模型，删除模型后不能通过自定义名称绕过。
const localSelection = []
const localModelView = mount(ModelSelect, {
  settings: {
    targetId: "codex-provider",
    model: "agent-model",
    protocol: "auto"
  },
  providers: [
    {
      id: "codex-provider",
      name: "API",
      cli: "codex",
      runtimeConfig: { mainModel: "agent-model" }
    }
  ],
  onChange: (value) => localSelection.push(value)
})
await tick()
await localModelView.state.selectModel(["local", "qwen3.5-0.8b"])
assert.equal(localSelection.at(-1).targetId, "local")
assert.equal(localSelection.at(-1).contextWindow, 32768)
installedAssistantModels = []
for (const callback of localListeners) await callback()
await tick()
assert.equal(
  localModelView.state.modelGroups.find((group) => group.value === "local")
    .children[0].disabled,
  true
)
localModelView.unmount()
config.state.selectTarget("account:test")
await tick()
assert.deepEqual(
  config.state.protocolOptions.map((option) => option.id),
  ["auto", "responses"]
)
config.state.selectTarget("disabled-provider")
await tick()
assert.equal(config.state.invalidTarget, true)
config.unmount()
assert.deepEqual(config.errors, [])

const originalBootstrap = assistantApi.bootstrap
let createdDisabledThread = false
const originalCreateThread = assistantApi.createThread
assistantApi.createThread = async () => {
  createdDisabledThread = true
  return originalCreateThread()
}
assistantApi.bootstrap = async () => ({
  threads: { threads: [], hasMore: false },
  state: { status: "idle", enabled: false },
  settings: {
    enabled: false,
    targetId: "codex-provider",
    model: "agent-model",
    protocol: "auto"
  }
})
const disabledView = mount(Assistant)
await tick()
assert.equal(disabledView.state.initialized, true)
assert.equal(disabledView.state.statusText, "已关闭")
assert.equal(disabledView.state.canSend, false)
assert.equal(createdDisabledThread, false)
disabledView.unmount()
assistantApi.bootstrap = originalBootstrap
assistantApi.createThread = originalCreateThread

deferListener = {}
const abandoned = mount(Assistant)
abandoned.unmount()
deferListener.finish()
await tick()
assert.equal(listeners.size, 0, "初始化中卸载也必须清理监听")
deferListener = null

const edit = {
  id: "edit-1",
  runId: "run-1",
  operation: "write",
  source: "原始文本",
  result: '{"enabled":true,"items":[1,2]}'
}
pendingEditors = [edit]
const editor = mount(JsonEditor)
await tick()
assert.equal(editor.state.sourceText, "原始文本")
assert.equal(editor.state.parsedJson.enabled, true)
assert.equal(editor.state.historyEntries.length, 1)
assert.equal(
  replies.at(-1).result.result,
  JSON.stringify(JSON.parse(edit.result), null, 2)
)
const secondEditor = mount(JsonEditor)
await tick()
for (const callback of editorListeners) callback(edit)
await tick()
assert.equal(
  replies.filter((reply) => reply.id === edit.id).length,
  1,
  "事件、快照与多个窗口不能重复执行"
)
for (const callback of editorListeners)
  callback({ id: "read-1", runId: "run-1", operation: "read" })
await tick()
assert.equal(replies.at(-1).result.source, "原始文本")
for (const callback of editorListeners)
  callback({
    id: "bad-1",
    runId: "run-1",
    operation: "write",
    result: "{invalid"
  })
await tick()
assert.ok(replies.at(-1).error)
assert.equal(
  editor.state.parsedJson.enabled,
  true,
  "无效 JSON 不覆盖现有编辑内容"
)
for (const callback of editorListeners)
  callback({
    ...edit,
    id: "cancel-1",
    runId: "cancelled",
    result: '{"enabled":false}'
  })
await tick()
assert.equal(editor.state.parsedJson.enabled, true, "已取消的写入不能执行")
editor.unmount()
secondEditor.unmount()
assert.equal(editorListeners.size, 0)
assert.deepEqual(editor.errors, [])
assert.deepEqual(secondEditor.errors, [])

// 真实挂载工作区目录树，验证展开状态、路径跳转和过期预览。
const workspaces = [
  { id: "default", name: "主工作区", category: "项目", path: "D:/main" },
  { id: "archive", name: "归档工作区", category: "资料", path: "D:/archive" }
]
assistantApi.workspaceCatalog = async () => ({
  activeId: "default",
  workspaces
})
assistantApi.selectWorkspace = async (activeId) => ({ activeId, workspaces })
const workspacePages = {
  "default::0": [
    ["文档", true],
    ["素材", true]
  ],
  "default:文档:0": [["文档/笔记", true]],
  "default:文档:1": [["文档/说明.txt", false]],
  "default:文档/笔记:0": [["文档/笔记/内容.txt", false]],
  "default:素材:0": [["素材/清单.txt", false]],
  "archive::0": [["备份.txt", false]]
}
assistantApi.workspaceFiles = async (path, offset, id) => {
  calls.push(["workspace-list", { path, offset, id }])
  const key = `${id}:${path}:${offset}`
  return {
    path,
    localPath: `${workspaces.find((item) => item.id === id).path}/${path}`,
    entries: workspacePages[key].map(([path, directory]) => ({
      path,
      directory,
      name: path.split("/").at(-1)
    })),
    nextOffset: key === "default:文档:0" ? 1 : null
  }
}
let finishWorkspacePreview
assistantApi.workspacePreview = async (path, id) => {
  calls.push(["workspace-preview", { path, id }])
  if (path.endsWith("说明.txt"))
    return new Promise((resolve) => {
      finishWorkspacePreview = resolve
    })
  return { path, kind: "text", content: `文件 ${path}` }
}
const workspaceView = mount(Assistant, {
  providers: [{ id: "codex-provider", name: "API", cli: "codex" }]
})
await tick()
const findWorkspaceNode = (predicate, root = workspaceView.root) => {
  const nodes = [root]
  for (const node of nodes) {
    if (predicate(node)) return node
    nodes.push(...node.children)
  }
}
const workspaceButton = (name, root) =>
  findWorkspaceNode(
    (node) =>
      node.type === "button" &&
      (node.props.title === name ||
        node.props["aria-label"] === name ||
        node.text.trim() === name ||
        node.children.some((child) => child.text.trim() === name)),
    root
  )
const clickWorkspace = async (name, root) => {
  const button = workspaceButton(name, root)
  assert.ok(button, `未找到工作区按钮 ${name}`)
  button.props.onClick()
  await tick()
}
const sidebar = () =>
  findWorkspaceNode(
    (node) => node.props.class === "assistant-workspace-sidebar"
  )
const pathBar = () =>
  findWorkspaceNode((node) => node.props.class === "assistant-path-bar")
const breadcrumbs = () =>
  workspaceView.state.workspaceBreadcrumbs.map(({ label }) => label)
const composerWorkspace = () =>
  findWorkspaceNode(
    (node) => node.props.class === "assistant-workspace-context"
  )
workspaceView.state.draft = "保留聊天草稿"
assert.equal(composerWorkspace(), undefined)
await clickWorkspace("工作区")
assert.deepEqual(breadcrumbs(), ["主工作区"])
const projectsHeading = findWorkspaceNode(
  (node) => node.type === "h3" && node.text.trim() === "项目",
  sidebar()
)
assert.ok(projectsHeading, "分类以分组标题展示")
assert.equal(projectsHeading.props["aria-expanded"], undefined)
assert.ok(
  workspaceButton("D:/archive", sidebar()),
  "未激活分类的工作区也直接显示"
)
assert.equal(composerWorkspace().props.title, "退出工作区 主工作区")
assert.equal(workspaceButton("上一级"), undefined)
assert.equal(
  findWorkspaceNode((node) => node.props.title === "刷新当前位置", sidebar()),
  undefined
)
await clickWorkspace("文档", sidebar())
await clickWorkspace("文档/笔记", sidebar())
await clickWorkspace("素材", sidebar())
assert.ok(workspaceButton("文档/笔记/内容.txt"), "展开其他分支后保留已有目录")
await clickWorkspace("文档", sidebar())
assert.equal(workspaceButton("文档/笔记/内容.txt"), undefined)
await clickWorkspace("文档", sidebar())
assert.ok(
  workspaceButton("文档/笔记/内容.txt"),
  "重开父目录后恢复子目录的展开状态"
)
await clickWorkspace("加载更多")
assert.deepEqual(calls.findLast(([type]) => type === "workspace-list")[1], {
  path: "文档",
  offset: 1,
  id: "default"
})
const chatPane = findWorkspaceNode(
  (node) =>
    node.props.class === "assistant-workspace" &&
    node.parent?.props.class?.includes("assistant-layout")
)
assert.ok(chatPane)
await clickWorkspace("文档/笔记/内容.txt")
assert.deepEqual(breadcrumbs(), ["主工作区", "文档", "笔记", "内容.txt"])
assert.ok(findWorkspaceNode((node) => node.props["aria-label"] === "文件预览"))
assert.notEqual(chatPane.style.display, "none", "分屏预览保留同一个聊天区")
await clickWorkspace("刷新当前位置")
assert.deepEqual(calls.findLast(([type]) => type === "workspace-list")[1], {
  path: "文档/笔记",
  offset: 0,
  id: "default"
})
assert.deepEqual(calls.at(-1), [
  "workspace-preview",
  { path: "文档/笔记/内容.txt", id: "default" }
])
await clickWorkspace("主工作区", pathBar())
assert.deepEqual(breadcrumbs(), ["主工作区"])
assert.equal(workspaceView.state.workspacePreview, null)
await clickWorkspace("文档/说明.txt")
await clickWorkspace("关闭预览")
finishWorkspacePreview({
  path: "文档/说明.txt",
  kind: "text",
  content: "过期结果"
})
await tick()
assert.deepEqual(breadcrumbs(), ["主工作区", "文档"])
assert.equal(workspaceView.state.workspacePreview, null)
assert.notEqual(chatPane.style.display, "none", "返回对话时恢复同一个聊天区")
assert.equal(workspaceView.state.draft, "保留聊天草稿")
await clickWorkspace("文档/说明.txt")
await clickWorkspace("D:/archive")
assert.deepEqual(breadcrumbs(), ["归档工作区"])
assert.equal(composerWorkspace().props.title, "退出工作区 归档工作区")
await clickWorkspace("备份.txt")
finishWorkspacePreview({
  path: "文档/说明.txt",
  kind: "text",
  content: "过期结果"
})
await tick()
assert.equal(workspaceView.state.workspacePreview.path, "备份.txt")
assert.equal(workspaceButton("关闭预览", pathBar()), undefined)
assert.ok(
  workspaceButton(
    "关闭预览",
    findWorkspaceNode((node) => node.props.class === "assistant-header-actions")
  ),
  "关闭预览图标位于顶部工具栏"
)
await clickWorkspace("关闭预览")
assert.equal(workspaceView.state.threadId, null)
assert.equal(workspaceView.state.draftWorkspaceId, "archive")
await workspaceView.state.submitChat("这个项目有什么文档？")
assert.equal(workspaceView.state.conversationWorkspaceId, "archive")
const archiveThreadId = workspaceView.state.threadId
assert.deepEqual(calls.findLast(([name]) => name === "send")[1], {
  threadId: null,
  message: "这个项目有什么文档？",
  images: [],
  workspaceMode: true,
  workspaceId: "archive"
})
await workspaceView.state.stop()
await tick()
await workspaceView.state.enterWorkspace("archive")
assert.equal(
  workspaceView.state.threadId,
  archiveThreadId,
  "进入工作区时加载最新正式会话"
)
const countBeforeDraft = workspaceView.state.threads.length
workspaceView.state.newThread("archive")
assert.equal(workspaceView.state.threadId, null)
assert.equal(
  workspaceView.state.threads.length,
  countBeforeDraft,
  "新建草稿不会插入空白会话"
)
await clickWorkspace("D:/main")
await clickWorkspace("文档/笔记/内容.txt")
assert.deepEqual(breadcrumbs(), ["主工作区", "文档", "笔记", "内容.txt"])
assert.ok(workspaceButton("D:/archive"), "其他工作区仍可切换")
assert.equal(workspaceButton("备份.txt"), undefined, "仅展示激活工作区的文件")
await clickWorkspace("D:/main")
assert.equal(workspaceButton("文档/笔记/内容.txt"), undefined)
await clickWorkspace("笔记", pathBar())
assert.ok(workspaceButton("文档/笔记/内容.txt"), "面包屑能重开被折叠的祖先")
await clickWorkspace("退出工作区 主工作区")
assert.equal(composerWorkspace(), undefined)
await workspaceView.state.submitChat("一般问题")
assert.equal(
  calls.findLast(([name]) => name === "send")[1].workspaceMode,
  undefined
)
await workspaceView.state.stop()
await tick()
assert.equal(workspaceView.state.workspacePreview, null)
assert.deepEqual(workspaceView.errors, [])
workspaceView.unmount()

console.log(
  "助手界面验证通过：流式恢复、历史竞态、Provider / 本地来源、工作区目录树与预览、停止、监听清理、JSON 写入回读、去重和取消保护"
)
