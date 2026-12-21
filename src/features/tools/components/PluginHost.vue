<template>
  <section class="plugin-host">
    <div v-if="!frameSrc" class="plugin-host-empty">未找到插件入口地址。</div>
    <iframe
      v-else
      ref="iframeRef"
      :key="frameKey"
      class="plugin-host-frame"
      :src="frameSrc"
      :title="plugin?.name || '插件'"
      sandbox="allow-scripts allow-same-origin allow-forms allow-downloads allow-popups"
      allow="clipboard-read; clipboard-write"
      @load="handleFrameLoad"
    />
  </section>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { listen } from "@tauri-apps/api/event"
import { getCurrentWebview } from "@tauri-apps/api/webview"
import { assistantApi, pluginApi, systemApi, toolboxApi } from "@/api"
import { createMessage } from "@/utils/message"

const props = defineProps({
  plugin: {
    type: Object,
    required: true
  },
  themeMode: {
    type: String,
    default: "light"
  },
  providers: {
    type: Array,
    default: () => []
  },
  runtimeModels: {
    type: Array,
    default: () => []
  },
  runtimeProfiles: {
    type: Array,
    default: () => []
  }
})

const iframeRef = ref(null)
const reloadNonce = ref(0)
const activeAiRequests = new Set()
let unlistenAiStream = null
let unsubscribeAssistantEditor = null
let unsubscribeBackendEvent = null
let backendListenerReady = null
let disposed = false
let unsubscribeFileDrop = null
let fileDropReady = null

const frameSrc = computed(() => {
  const devUrl = import.meta.env.DEV
    ? String(props.plugin?.devUrl || "").trim()
    : ""
  if (devUrl) return devUrl
  const entryUrl = String(props.plugin?.entryUrl || "").trim()
  if (!entryUrl) return ""
  // 同版本号重装时带上 installedAt，避免 WebView2 命中旧版 index.html 缓存。
  const installedAt = props.plugin?.installedAt
  if (!installedAt) return entryUrl
  const sep = entryUrl.includes("?") ? "&" : "?"
  return `${entryUrl}${sep}t=${installedAt}`
})

const frameKey = computed(
  () =>
    `${props.plugin?.id || ""}:${props.plugin?.version || ""}:${props.plugin?.installedAt || ""}:${frameSrc.value}:${reloadNonce.value}`
)

const themeCssVarNames = [
  "--color-page",
  "--color-panel",
  "--color-panel-soft",
  "--color-line",
  "--color-line-strong",
  "--color-text",
  "--color-text-muted",
  "--color-text-soft",
  "--color-primary",
  "--color-primary-solid",
  "--color-primary-soft",
  "--color-accent",
  "--color-accent-soft",
  "--color-success",
  "--color-success-soft",
  "--color-success-line",
  "--color-warning",
  "--color-warning-soft",
  "--color-warning-line",
  "--color-danger",
  "--color-danger-soft",
  "--color-danger-line",
  "--color-info-line",
  "--color-json-key",
  "--color-json-string",
  "--color-json-number",
  "--color-json-boolean",
  "--color-json-null",
  "--shadow-panel",
  "--font-size-xs",
  "--font-size-sm",
  "--font-size-base",
  "--font-size-lg",
  "--font-size-xl"
]

function collectThemeVars() {
  const style = window.getComputedStyle(document.documentElement)
  const cssVars = {}
  for (const name of themeCssVarNames) {
    const value = style.getPropertyValue(name).trim()
    if (value) cssVars[name] = value
  }
  return cssVars
}

function postToPlugin(message) {
  const win = iframeRef.value?.contentWindow
  if (!win) return
  win.postMessage(message, "*")
}

function syncThemeToPlugin() {
  postToPlugin({
    type: "mt:event",
    event: "host:theme",
    payload: {
      theme: props.themeMode === "dark" ? "dark" : "light",
      cssVars: collectThemeVars()
    }
  })
}

function buildAiContext() {
  const codexProfile = (props.runtimeProfiles || []).find(
    (item) => item.cli === "codex"
  )
  const provider = (props.providers || []).find(
    (item) => item.id === codexProfile?.providerId
  )
  const models = []
  const seen = new Set()
  const rawModels = [
    codexProfile?.model,
    provider?.runtimeConfig?.mainModel,
    ...(props.runtimeModels || [])
      .filter((item) => item.providerId === provider?.id)
      .map((item) => item.name || item.id)
  ]
  for (const model of rawModels) {
    const value = String(model || "").trim()
    if (!value || seen.has(value)) continue
    seen.add(value)
    models.push(value)
  }
  return {
    providerId: provider?.id || "",
    providerName: provider?.name || "",
    enabled: provider ? provider.enabled !== false : false,
    hasApiKey: Boolean(provider?.hasApiKey),
    defaultModel: models[0] || "",
    models
  }
}

function syncAiContextToPlugin() {
  const permissions = Array.isArray(props.plugin?.permissions)
    ? props.plugin.permissions
    : []
  if (!permissions.includes("ai.context")) return
  postToPlugin({
    type: "mt:event",
    event: "host:ai-context",
    payload: buildAiContext()
  })
}

async function ensureAiStreamListener() {
  if (unlistenAiStream) return
  const stop = await listen("tools:ai-stream", (event) => {
    const payload = event.payload || {}
    if (!payload.requestId || !activeAiRequests.has(payload.requestId)) return
    postToPlugin({
      type: "mt:event",
      event: "ai:stream",
      payload
    })
    if (payload.type === "done" || payload.type === "error") {
      activeAiRequests.delete(payload.requestId)
    }
  })
  if (disposed) {
    stop()
    return
  }
  unlistenAiStream = stop
}

async function ensureAssistantEditorListener() {
  const permissions = Array.isArray(props.plugin?.permissions)
    ? props.plugin.permissions
    : []
  if (!permissions.includes("assistant.editor") || unsubscribeAssistantEditor) {
    return
  }
  const stop = await assistantApi.onEditorRequest((request) => {
    postToPlugin({
      type: "mt:event",
      event: "assistant:editor-request",
      payload: request
    })
  })
  if (disposed) {
    stop()
    return
  }
  unsubscribeAssistantEditor = stop
}

async function ensureFileDropListener() {
  if (unsubscribeFileDrop || !props.plugin?.permissions?.includes("files.drop"))
    return
  if (fileDropReady) return fileDropReady
  fileDropReady = getCurrentWebview()
    .onDragDropEvent((event) => {
      if (event.payload.type === "drop") {
        const rect = iframeRef.value?.getBoundingClientRect()
        const position = event.payload.position
        const scale = window.devicePixelRatio || 1
        if (
          rect &&
          position &&
          (position.x / scale < rect.left ||
            position.x / scale > rect.right ||
            position.y / scale < rect.top ||
            position.y / scale > rect.bottom)
        )
          return
      }
      postToPlugin({
        type: "mt:event",
        event: "host:drag-drop",
        payload: event.payload
      })
    })
    .then((stop) => {
      if (disposed) stop()
      else unsubscribeFileDrop = stop
    })
    .finally(() => {
      fileDropReady = null
    })
  return fileDropReady
}

async function ensureBackendEventListener() {
  const permissions = Array.isArray(props.plugin?.permissions)
    ? props.plugin.permissions
    : []
  if (!permissions.includes("backend.process") || unsubscribeBackendEvent) {
    return
  }
  if (backendListenerReady) return backendListenerReady
  backendListenerReady = subscribeBackendEvents().finally(() => {
    backendListenerReady = null
  })
  return backendListenerReady
}

async function subscribeBackendEvents() {
  const stop = await pluginApi.onBackendEvent((payload) => {
    if (!payload || payload.pluginId !== props.plugin?.id) return
    postToPlugin({
      type: "mt:event",
      event: "backend:event",
      payload: {
        event: payload.event,
        payload: payload.payload
      }
    })
  })
  if (disposed) {
    stop()
    return
  }
  unsubscribeBackendEvent = stop
}

function resolveRequiredPermission(method) {
  if (method === "storage.get") return "storage.read"
  if (method === "storage.set" || method === "storage.delete") {
    return "storage.write"
  }
  if (method === "ai.getContext") return "ai.context"
  if (method === "ai.request") return "ai.request"
  if (
    method === "assistant.editorClaim" ||
    method === "assistant.editorResult" ||
    method === "assistant.editorPending"
  ) {
    return "assistant.editor"
  }
  if (method === "backend.call" || method === "backend.stop") {
    return "backend.process"
  }
  return method
}

function handleFrameLoad() {
  syncThemeToPlugin()
  syncAiContextToPlugin()
}

// 权限白名单：只执行插件 manifest 中已声明的能力
async function invokeHostMethod(method, payload) {
  const permissions = Array.isArray(props.plugin?.permissions)
    ? props.plugin.permissions
    : []
  if (/^(traffic|networkQuality|inputShare|codexPets|ports)\./.test(method)) {
    throw new Error("插件页面仍使用旧通信接口，请更新插件后重新打开：" + method)
  }
  const required = resolveRequiredPermission(method)
  if (!permissions.includes(required)) {
    throw new Error(`插件未声明权限：${required}`)
  }

  if (method === "system.openExternal") {
    return systemApi.openExternal(payload)
  }
  if (method === "system.saveFile") {
    return systemApi.saveFile(payload)
  }
  if (method === "system.selectFile") return systemApi.selectFile(payload)
  if (method === "system.selectFiles") return systemApi.selectFiles(payload)
  if (method === "system.selectDirectory")
    return systemApi.selectDirectory(payload)
  if (method === "system.openPath") {
    return systemApi.openPath(payload)
  }
  if (method === "storage.get") {
    const res = await pluginApi.storageGet({
      pluginId: props.plugin.id,
      key: payload?.key
    })
    return res?.value ?? null
  }
  if (method === "storage.set") {
    return pluginApi.storageSet({
      pluginId: props.plugin.id,
      key: payload?.key,
      value: payload?.value
    })
  }
  if (method === "storage.delete") {
    return pluginApi.storageDelete({
      pluginId: props.plugin.id,
      key: payload?.key
    })
  }
  if (method === "ai.getContext") {
    return buildAiContext()
  }
  if (method === "ai.request") {
    const requestId = String(payload?.requestId || "").trim()
    if (!requestId) {
      throw new Error("缺少 AI 请求 ID。")
    }
    await ensureAiStreamListener()
    activeAiRequests.add(requestId)
    try {
      return await toolboxApi.requestPluginAi({
        requestId,
        endpoint: payload?.endpoint || "/responses",
        method: payload?.method || "POST",
        model: payload?.model,
        body: payload?.body || {}
      })
    } catch (error) {
      activeAiRequests.delete(requestId)
      throw error
    }
  }
  if (method === "assistant.editorClaim") {
    return assistantApi.editorClaim(payload)
  }
  if (method === "assistant.editorResult") {
    return assistantApi.editorResult(payload)
  }
  if (method === "assistant.editorPending") {
    await ensureAssistantEditorListener()
    return assistantApi.editorPending()
  }
  if (method === "backend.call") {
    await ensureFileDropListener()
    await ensureBackendEventListener()
    return pluginApi.backendCall({
      pluginId: props.plugin.id,
      method: payload?.method,
      payload: payload?.payload
    })
  }
  if (method === "backend.stop") {
    return pluginApi.backendStop({
      pluginId: props.plugin.id
    })
  }
  throw new Error(`宿主暂不支持的方法：${method}`)
}

async function handleWindowMessage(event) {
  const win = iframeRef.value?.contentWindow
  if (!win || event.source !== win) return
  const data = event.data
  if (!data || typeof data !== "object") return

  if (data.type === "mt:ready") {
    syncThemeToPlugin()
    syncAiContextToPlugin()
    ensureAssistantEditorListener().catch(() => {})
    ensureBackendEventListener().catch(() => {})
    ensureFileDropListener().catch(() => {})
    return
  }

  if (data.type === "mt:event" && data.event === "ui.toast") {
    const type = data.payload?.type
    const text = String(data.payload?.message || "")
    if (!text) return
    if (type === "success") createMessage.success(text)
    else if (type === "error") createMessage.error(text)
    else if (type === "warning") createMessage.warning(text)
    else createMessage.info(text)
    return
  }

  if (data.type === "mt:call" && data.requestId && data.method) {
    try {
      const result = await invokeHostMethod(data.method, data.payload)
      postToPlugin({
        type: "mt:response",
        requestId: data.requestId,
        result
      })
    } catch (error) {
      postToPlugin({
        type: "mt:response",
        requestId: data.requestId,
        error: error?.message || String(error)
      })
    }
  }
}

function reload() {
  reloadNonce.value += 1
}

defineExpose({ reload })

watch(
  () => props.themeMode,
  () => syncThemeToPlugin()
)

watch(
  [
    () => props.providers,
    () => props.runtimeModels,
    () => props.runtimeProfiles
  ],
  () => syncAiContextToPlugin(),
  { deep: true }
)

onMounted(() => {
  window.addEventListener("message", handleWindowMessage)
})

onBeforeUnmount(() => {
  disposed = true
  activeAiRequests.clear()
  unlistenAiStream?.()
  unsubscribeAssistantEditor?.()
  unsubscribeBackendEvent?.()
  unsubscribeFileDrop?.()
  window.removeEventListener("message", handleWindowMessage)
})
</script>

<style scoped lang="less">
.plugin-host {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  overflow: hidden;
  // 插件页面自带卡片边框与圆角，宿主不再额外描边，避免外框与插件边框叠成两层。
  background: transparent;

  .plugin-host-frame {
    width: 100%;
    height: 100%;
    flex: 1;
    border: 0;
    background: var(--color-page);
  }

  .plugin-host-empty {
    display: flex;
    flex: 1;
    align-items: center;
    justify-content: center;
    color: var(--color-text-muted);
    font-size: var(--font-size-base);
  }
}
</style>
