import { computed, ref } from "vue"
import { extractAgyErrorCode } from "./useAntigravityLogin"

const REAUTH_CODES = new Set([
  "AGY_LOGIN_REQUIRED",
  "AGY_AUTH_EXPIRED",
  "AGY_SCOPE_REQUIRED"
])

export function isAntigravityReauthError(error) {
  const code = extractAgyErrorCode(error)
  if (REAUTH_CODES.has(code)) return true
  const raw = String(error?.message || error || "")
  return /invalid_grant|invalid_token|token_expired|refresh_token_(?:expired|reused|invalidated)|授权已失效|访问凭据无效|凭据已过期|缺少 refresh_token|ANTIGRAVITY_UNIFIED_LOGIN_UNAVAILABLE|ANTIGRAVITY_QUOTA_AUTH_REQUIRED/i.test(
    raw
  )
}

export function classifyAntigravityReauthReason(error) {
  const code = extractAgyErrorCode(error)
  if (code === "AGY_SCOPE_REQUIRED") return "scope"
  const raw = String(error?.message || error || "")
  if (/insufficient_scope|授权范围不足/i.test(raw)) return "scope"
  return "login"
}

const queue = ref([])
const active = ref(null)
const pendingByAccount = new Map()

function pump() {
  if (active.value || !queue.value.length) return
  active.value = queue.value.shift()
}

export function useAntigravityRecovery() {
  const activeRequest = computed(() => active.value)

  function requestReauth(providerId, error, provider = null) {
    if (!providerId) return Promise.resolve(false)
    if (pendingByAccount.has(providerId)) {
      return pendingByAccount.get(providerId)
    }
    const reason = classifyAntigravityReauthReason(error)
    const promise = new Promise((resolve) => {
      const entry = {
        providerId,
        provider,
        reason,
        errorCode: extractAgyErrorCode(error),
        message:
          reason === "scope"
            ? "当前账号授权范围不足，重新授权后将自动继续原操作。"
            : "当前账号授权已失效，重新授权后将自动继续原操作。",
        finish(success) {
          pendingByAccount.delete(providerId)
          if (active.value?.providerId === providerId) {
            active.value = null
          }
          resolve(Boolean(success))
          pump()
        }
      }
      queue.value.push(entry)
      pump()
    })
    pendingByAccount.set(providerId, promise)
    return promise
  }

  async function withAntigravityRecovery(
    providerId,
    action,
    { provider = null, onRecovered = null } = {}
  ) {
    try {
      return await action()
    } catch (error) {
      if (!isAntigravityReauthError(error)) {
        throw error
      }
      const recovered = await requestReauth(providerId, error, provider)
      if (!recovered) {
        const cancelled = new Error("[AGY_LOGIN_CANCELLED] 已取消重新授权")
        throw cancelled
      }
      await onRecovered?.()
      return action()
    }
  }

  return {
    activeRequest,
    withAntigravityRecovery,
    requestReauth,
    isAntigravityReauthError
  }
}
