import { fault, object, uuid } from "./direct-protocol.js"

const string = (maxLength, minLength = 1) => ({ type: "string", minLength, maxLength })
const integer = (minimum, maximum) => ({ type: "integer", minimum, maximum })
const ref = { type: "string", pattern: uuid.source }
const boolean = { type: "boolean" }
const choice = (...values) => ({ enum: values })
const shape = (properties, ...required) => ({
  type: "object", properties, required, additionalProperties: false
})
const tab = { tabId: ref }
const selector = string(2000)
const action = { ...tab, target: shape({ ref }, "ref") }
const read = "read"
const confirm = "confirm"
const tool = (description, result, permission, inputSchema) => ({
  description, result, permission, inputSchema,
  requiresUserInteraction: permission === confirm
})

export const directTools = Object.freeze({
  list_tabs: tool("列出本次授权的目标标签", "目标 tabId 与标签信息", read, shape({})),
  inspect_page: tool("读取目标文档快照和元素引用", "标题、页面内容及元素引用", read, shape(tab)),
  read_page: tool("分页读取目标文档的 HTML", "HTML、captureId 和 nextOffset", read, shape({
    ...tab, selector, elementId: ref, captureId: ref,
    offset: integer(0, 512_000), maxLength: integer(1000, 40_000)
  })),
  read_fields: tool("读取已渲染字段", "各名称的匹配数量及值", read, shape({
    ...tab,
    fields: {
      type: "array", minItems: 1, maxItems: 12,
      items: shape({ name: string(80), selector, field: choice("text", "href", "checked", "exists") }, "name", "selector", "field")
    }
  }, "fields")),
  read_table: tool("分页读取可见 HTML 表格", "行、合并跨度及下一页偏移", read, shape({
    ...tab, selector, offset: integer(0, 512_000), limit: integer(1, 20)
  }, "selector")),
  click_element: tool("点击当前任务观察到的可见元素", "动作凭据及页面验证状态", confirm, shape(action, "target")),
  fill_element: tool("填写当前任务观察到的文本控件", "动作凭据及页面验证状态", confirm, shape({
    ...action, text: string(2000, 0), clear: boolean
  }, "target", "text")),
  read_action_receipts: tool("读取已授权站点的动作凭据", "最近的动作凭据", read, shape(tab))
})

const unavailableTools = {
  open_tab: "标签创建",
  switch_tab: "切换控制目标",
  close_tab: "关闭标签",
  navigate_page: "导航",
  wait_for_page: "等待页面条件",
  hover_element: "悬停",
  select_option: "选择下拉项",
  press_key: "按键",
  scroll_page: "滚动",
  drag_element: "拖动",
  browser_plan: "连续动作",
  capture_page: "截图",
  download_file: "下载",
  download_status: "下载状态",
  upload_files: "上传",
  inspect_network: "网络观察",
  execute_page_script: "执行页面脚本",
  reconcile_action: "更新凭据核对状态"
}

export function toolDirectory(active, supported) {
  return [
    ...Object.entries(directTools).map(([name, spec]) => ({
      name, ...spec, available: active,
      reason: active ? null : supported ? "需要先获得目标文档接管权" : "当前 Chrome 无法关闭 SIMO 侧栏"
    })),
    ...Object.entries(unavailableTools).map(([name, description]) => ({
      name, description, available: false, reason: "此版本的直连接口尚未提供此能力"
    }))
  ]
}

function matches(schema, value) {
  if (schema.enum) return schema.enum.includes(value)
  if (schema.type === "object")
    return object(value) &&
      schema.required.every((key) => Object.hasOwn(value, key)) &&
      Object.entries(value).every(([key, entry]) =>
        Object.hasOwn(schema.properties, key) && matches(schema.properties[key], entry)
      )
  if (schema.type === "array")
    return Array.isArray(value) && value.length >= schema.minItems &&
      value.length <= schema.maxItems && value.every((entry) => matches(schema.items, entry))
  if (schema.type === "string")
    return typeof value === "string" && (schema.pattern ? uuid.test(value) :
      value.length >= schema.minLength && value.length <= schema.maxLength)
  if (schema.type === "integer")
    return Number.isSafeInteger(value) && value >= schema.minimum && value <= schema.maximum
  return schema.type === "boolean" && typeof value === "boolean"
}

export function validateTool(method, args) {
  if (!Object.hasOwn(directTools, method))
    throw fault("TOOL_UNAVAILABLE", "此工具未对本机 Agent 开放")
  const spec = directTools[method]
  if (!matches(spec.inputSchema, args))
    throw fault("INVALID_ARGS", "工具参数与 tools.list 返回的 Schema 不匹配")
  if (method === "read_page" && args.selector && args.elementId)
    throw fault("INVALID_ARGS", "selector 和 elementId 只能指定其中一个")
  return spec
}
