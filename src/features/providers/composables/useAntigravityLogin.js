import { computed, ref } from "vue"
import { antigravityApi } from "@/api/modules/antigravity"

const TERMINAL_STATUSES = new Set(["success", "failed", "cancelled", "expired"])

export function extractAgyErrorCode(error) {
  const message = String(error?.message || error || "")
  const match = message.match(/\[(AGY_[A-Z_]+)\]/)
  return match ? match[1] : ""
}

export function stripAgyErrorPrefix(error) {
  const message = String(error?.message || error || "")
  return message
    .replace(/^系统调用失败[：:]\s*/, "")
    .replace(/^\[AGY_[A-Z_]+\]\s*/, "")
}

export function useAntigravityLogin() {
  const cliInfo = ref(null)
  const cliLoading = ref(false)
  const loginState = ref({ status: "idle", message: "" })
  const busy = ref(false)
  const failed = ref(false)
  const message = ref("")
  const manualInput = ref("")

  let pollTimer = null
  let stopped = false
  let requestSeq = 0

  const status = computed(() => loginState.value?.status || "idle")
  const flowId = computed(() => loginState.value?.flowId || "")
  const waiting = computed(() =>
    [
      "preparing",
      "starting_cli",
      "waiting_authorization",
      "verifying",
      "saving"
    ].includes(status.value)
  )
  const showSteps = computed(
    () =>
      waiting.value ||
      status.value === "failed" ||
      status.value === "expired"
  )
  const errorDetail = computed(() => loginState.value?.errorDetail || "")
  const codeSubmitted = computed(() => Boolean(loginState.value?.codeSubmitted))
  const failedStep = computed(() => loginState.value?.failedStep || "")
  const showManualSubmit = computed(
    () =>
      status.value === "waiting_authorization" &&
      loginState.value?.requiresManualInput !== false
  )

  async function detectCli() {
    cliLoading.value = true
    try {
      cliInfo.value = await antigravityApi.cliInfo()
      return cliInfo.value
    } catch (error) {
      cliInfo.value = {
        installed: false,
        status: "missing",
        message: stripAgyErrorPrefix(error),
        capabilities: {}
      }
      return cliInfo.value
    } finally {
      cliLoading.value = false
    }
  }

  function stopPolling() {
    clearTimeout(pollTimer)
    pollTimer = null
  }

  async function poll(seq = requestSeq, targetFlowId = flowId.value) {
    if (stopped || seq !== requestSeq) return
    try {
      const result = await antigravityApi.loginState(targetFlowId)
      if (stopped || seq !== requestSeq) return
      loginState.value = result || {}
      message.value = result?.message || ""
      failed.value = result?.status === "failed" || result?.status === "expired"
      if (TERMINAL_STATUSES.has(result?.status)) {
        stopPolling()
        return result
      }
    } catch (error) {
      if (stopped || seq !== requestSeq) return
      failed.value = true
      message.value = stripAgyErrorPrefix(error)
    }
    if (!stopped && seq === requestSeq && waiting.value) {
      pollTimer = setTimeout(() => poll(seq, targetFlowId), 900)
    }
    return null
  }

  async function start({ providerId, proxy } = {}, onSuccess) {
    busy.value = true
    failed.value = false
    message.value = ""
    manualInput.value = ""
    const seq = ++requestSeq
    stopPolling()
    try {
      loginState.value = {
        status: "preparing",
        message: "正在检查 Antigravity CLI 环境…"
      }
      const result = await antigravityApi.login({
        providerId,
        proxy
      })
      if (stopped || seq !== requestSeq) {
        if (result?.flowId) await antigravityApi.cancelLogin(result.flowId)
        return null
      }
      loginState.value = result || {}
      message.value = result?.message || ""
      failed.value = result?.status === "failed"
      if (result?.status === "success") {
        onSuccess?.(result)
        return result
      }
      if (waiting.value) {
        const activeFlow = result.flowId
        const pollLoop = async () => {
          const finalState = await poll(seq, activeFlow)
          if (finalState?.status === "success") onSuccess?.(finalState)
        }
        pollTimer = setTimeout(pollLoop, 900)
      }
      return result
    } catch (error) {
      failed.value = true
      const code = extractAgyErrorCode(error)
      message.value = stripAgyErrorPrefix(error)
      loginState.value = {
        status: "failed",
        errorCode: code,
        message: message.value
      }
      return null
    } finally {
      busy.value = false
    }
  }

  async function submit(inputOverride) {
    const value = String(inputOverride ?? manualInput.value ?? "").trim()
    if (!value) {
      failed.value = true
      message.value = "请粘贴官方返回的授权码或回调地址"
      return false
    }
    busy.value = true
    failed.value = false
    try {
      const result = await antigravityApi.loginSubmit(flowId.value, value)
      loginState.value = result || loginState.value
      message.value = result?.message || "已提交授权结果，正在验证…"
      manualInput.value = ""
      return true
    } catch (error) {
      failed.value = true
      message.value = stripAgyErrorPrefix(error)
      return false
    } finally {
      busy.value = false
    }
  }

  async function cancel() {
    requestSeq += 1
    stopPolling()
    const currentFlow = flowId.value
    busy.value = true
    try {
      loginState.value = await antigravityApi.cancelLogin(currentFlow)
      message.value = loginState.value?.message || "已取消 Google 登录"
      failed.value = false
      manualInput.value = ""
      return true
    } catch (error) {
      failed.value = true
      message.value = stripAgyErrorPrefix(error)
      return false
    } finally {
      busy.value = false
    }
  }

  function dispose() {
    stopped = true
    requestSeq += 1
    stopPolling()
    if (waiting.value) {
      antigravityApi.cancelLogin(flowId.value).catch(() => {})
    }
  }

  return {
    cliInfo,
    cliLoading,
    loginState,
    status,
    flowId,
    busy,
    failed,
    message,
    manualInput,
    waiting,
    showSteps,
    errorDetail,
    codeSubmitted,
    failedStep,
    showManualSubmit,
    detectCli,
    start,
    submit,
    cancel,
    dispose
  }
}
