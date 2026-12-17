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
      @load="handleFrameLoad"
    />
  </section>
</template>

<script setup>
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue"
import { listen } from "@tauri-apps/api/event"
import {
  assistantApi,
  networkQualityApi,
  pluginApi,
  systemApi,
  toolboxApi
} from "@/api"
import { trafficMonitorApi } from "@/api/modules/traffic-monitor"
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
let unsubscribeNetworkQuality = null
let disposed = false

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
  const stop = await listen("tools:json-agent-stream", (event) => {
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

async function ensureNetworkQualityListener() {
  const permissions = Array.isArray(props.plugin?.permissions)
    ? props.plugin.permissions
    : []
  if (!permissions.includes("network.quality") || unsubscribeNetworkQuality) {
    return
  }
  const stop = await networkQualityApi.onProgress((payload) => {
    postToPlugin({
      type: "mt:event",
      event: "network-quality:progress",
      payload
    })
  })
  if (disposed) {
    stop()
    return
  }
  unsubscribeNetworkQuality = stop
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
  if (
    method === "codexPets.list" ||
    method === "codexPets.rename" ||
    method === "codexPets.toggle" ||
    method === "codexPets.delete"
  ) {
    return "codex.pets"
  }
  if (method === "ports.list") {
    return "ports.read"
  }
  if (method === "ports.terminate") {
    return "ports.terminate"
  }
  if (
    method === "networkQuality.run" ||
    method === "networkQuality.cancel" ||
    method === "networkQuality.exportReport"
  ) {
    return "network.quality"
  }
  if (
    method === "traffic.snapshot" ||
    method === "traffic.installedApps" ||
    method === "traffic.appIcons" ||
    method === "traffic.checkProxy" ||
    method === "traffic.getProfile" ||
    method === "traffic.previewRule"
  ) {
    return "traffic.read"
  }
  if (method === "traffic.saveProfile") {
    return "traffic.write"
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
  if (method === "system.openPath") {
    return systemApi.openPath(payload)
  }
  if (method === "images.export") {
    return toolboxApi.exportImages(payload)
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
      return await toolboxApi.requestJsonAgent({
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
  if (method === "codexPets.list") {
    return toolboxApi.listCodexPets()
  }
  if (method === "codexPets.rename") {
    return toolboxApi.renameCodexPet(payload)
  }
  if (method === "codexPets.toggle") {
    return toolboxApi.toggleCodexPet(payload)
  }
  if (method === "codexPets.delete") {
    return toolboxApi.deleteCodexPet(payload)
  }
  if (method === "ports.list") {
    return toolboxApi.listPorts()
  }
  if (method === "ports.terminate") {
    return toolboxApi.terminatePortProcess(payload)
  }
  if (method === "networkQuality.run") {
    await ensureNetworkQualityListener()
    return networkQualityApi.run(payload)
  }
  if (method === "networkQuality.cancel") {
    return networkQualityApi.cancel(payload)
  }
  if (method === "networkQuality.exportReport") {
    return networkQualityApi.exportReport(payload)
  }
  if (method === "traffic.snapshot") {
    return trafficMonitorApi.snapshot()
  }
  if (method === "traffic.installedApps") {
    return trafficMonitorApi.installedApps()
  }
  if (method === "traffic.appIcons") {
    return trafficMonitorApi.appIcons(payload)
  }
  if (method === "traffic.checkProxy") {
    return trafficMonitorApi.checkProxy(payload)
  }
  if (method === "traffic.getProfile") {
    return trafficMonitorApi.getProfile()
  }
  if (method === "traffic.previewRule") {
    return trafficMonitorApi.previewRule(payload)
  }
  if (method === "traffic.saveProfile") {
    return trafficMonitorApi.saveProfile(payload)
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
    ensureNetworkQualityListener().catch(() => {})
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
  unsubscribeNetworkQuality?.()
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
  border: 1px solid var(--color-line);
  border-radius: 10px;
  background: var(--color-panel);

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
