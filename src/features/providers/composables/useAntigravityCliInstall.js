import { computed, ref } from "vue"
import { antigravityApi } from "@/api/modules/antigravity"
import { request } from "@/api/request"
import { createMessage } from "@/utils/message"

const ACTIVE_STATUSES = new Set([
  "checking",
  "downloading",
  "verifying",
  "replacing"
])

export function useAntigravityCliInstall({ onInstalled, onError } = {}) {
  const installState = ref({ status: "idle", progress: 0, message: "" })
  let pollTimer = null
  let disposed = false

  const installing = computed(() =>
    ACTIVE_STATUSES.has(installState.value?.status)
  )

  function stopPolling() {
    clearTimeout(pollTimer)
    pollTimer = null
  }

  async function finalizeInstalled(result) {
    if (result.updatedConfiguredPath) {
      await request("settings:save", {
        antigravityCliPath: result.updatedConfiguredPath
      }).catch(() => {})
    }
    await onInstalled?.(result)
    createMessage.success(result.message || "Antigravity CLI 已安装就绪")
  }

  async function poll(taskId) {
    if (disposed) return
    try {
      const result = await antigravityApi.cliInstallStatus(taskId)
      if (disposed) return
      installState.value = result || {
        status: "idle",
        progress: 0,
        message: ""
      }
      if (ACTIVE_STATUSES.has(result?.status)) {
        pollTimer = setTimeout(() => poll(result.taskId || taskId), 350)
        return
      }
      stopPolling()
      if (result?.status === "installed") {
        await finalizeInstalled(result)
      } else if (result?.status === "failed") {
        const msg = result.message || "Antigravity CLI 安装失败"
        onError?.(msg)
        createMessage.error(msg)
      }
    } catch (error) {
      if (disposed) return
      stopPolling()
      const msg = error?.message || String(error)
      installState.value = { status: "failed", progress: 0, message: msg }
      onError?.(msg)
    }
  }

  async function startInstall() {
    stopPolling()
    try {
      const result = await antigravityApi.cliInstallStart()
      installState.value = result || {}
      if (ACTIVE_STATUSES.has(result?.status)) {
        pollTimer = setTimeout(() => poll(result.taskId), 300)
      } else if (result?.status === "installed") {
        await finalizeInstalled(result)
      }
    } catch (error) {
      const msg = error?.message || String(error)
      onError?.(msg)
      createMessage.error(msg)
    }
  }

  async function cancelInstall() {
    stopPolling()
    try {
      installState.value = await antigravityApi.cliInstallCancel(
        installState.value?.taskId
      )
    } catch (error) {
      createMessage.error(error?.message || String(error))
    }
  }

  async function resumeIfActive() {
    try {
      const existing = await antigravityApi.cliInstallStatus()
      if (!disposed && ACTIVE_STATUSES.has(existing?.status)) {
        installState.value = existing
        pollTimer = setTimeout(() => poll(existing.taskId), 300)
      }
    } catch {
      // 忽略初始任务查询失败
    }
  }

  function dispose() {
    disposed = true
    stopPolling()
  }

  return {
    installState,
    installing,
    startInstall,
    cancelInstall,
    resumeIfActive,
    dispose
  }
}
