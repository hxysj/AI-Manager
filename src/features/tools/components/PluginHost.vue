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
import { systemApi, toolboxApi } from "@/api"
import { createMessage } from "@/utils/message"

const props = defineProps({
  plugin: {
    type: Object,
    required: true
  },
  themeMode: {
    type: String,
    default: "light"
  }
})

const iframeRef = ref(null)
const reloadNonce = ref(0)

const frameSrc = computed(() => {
  const devUrl = import.meta.env.DEV ? String(props.plugin?.devUrl || "").trim() : ""
  return devUrl || String(props.plugin?.entryUrl || "").trim()
})

const frameKey = computed(
  () =>
    `${props.plugin?.id || ""}:${props.plugin?.version || ""}:${frameSrc.value}:${reloadNonce.value}`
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

function handleFrameLoad() {
  syncThemeToPlugin()
}

// 权限白名单：只执行插件 manifest 中已声明的能力
async function invokeHostMethod(method, payload) {
  const permissions = Array.isArray(props.plugin?.permissions)
    ? props.plugin.permissions
    : []
  if (!permissions.includes(method)) {
    throw new Error(`插件未声明权限：${method}`)
  }

  if (method === "system.openExternal") {
    return systemApi.openExternal(payload)
  }
  if (method === "system.saveFile") {
    return systemApi.saveFile(payload)
  }
  if (method === "images.export") {
    return toolboxApi.exportImages(payload)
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

onMounted(() => {
  window.addEventListener("message", handleWindowMessage)
})

onBeforeUnmount(() => {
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
