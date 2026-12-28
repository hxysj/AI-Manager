function toNumber(value) {
  if (typeof value === "number" && Number.isFinite(value)) return value
  if (typeof value === "string" && value.trim() !== "") {
    const parsed = Number(value)
    if (Number.isFinite(parsed)) return parsed
  }
  return null
}

function firstNumber(obj, keys) {
  if (!obj || typeof obj !== "object") return null
  for (const key of keys) {
    const val = toNumber(obj[key])
    if (val !== null) return val
  }
  return null
}

function firstString(obj, keys) {
  if (!obj || typeof obj !== "object") return ""
  for (const key of keys) {
    if (typeof obj[key] === "string" && obj[key].trim()) {
      return obj[key].trim()
    }
  }
  return ""
}

function unwrapData(node) {
  if (!node || typeof node !== "object") return null
  if (node.data && typeof node.data === "object") return node.data
  return node
}

function extractPackages(resourceData) {
  if (!resourceData) return []
  if (Array.isArray(resourceData)) return resourceData
  for (const key of [
    "packages",
    "packageList",
    "resources",
    "resourceList",
    "items",
    "list",
    "Response"
  ]) {
    const candidate = resourceData[key]
    if (Array.isArray(candidate)) return candidate
    if (candidate && typeof candidate === "object") {
      if (Array.isArray(candidate.Accounts)) return candidate.Accounts
      if (Array.isArray(candidate.List)) return candidate.List
    }
  }
  return []
}

/**
 * 统一解析国内版 Cycle* 周期资源与国际版资源包/赠送/订阅/加量包积分。
 */
export function parseWorkBuddyQuota(account) {
  const quotaRaw = account?.quotaRaw || {}
  const resourceData = unwrapData(quotaRaw.userResource)
  const dosageData = unwrapData(quotaRaw.dosage)
  const fetchedAt = toNumber(quotaRaw.fetchedAt) || 0

  const packages = []
  let total = 0
  let remaining = 0
  let used = 0
  let hasData = false
  let resetAt = ""

  // 国内版顶层 Cycle* 字段
  const cycleTotal = firstNumber(resourceData, [
    "CycleTotalCapacity",
    "cycleTotalCapacity",
    "totalCapacity",
    "totalCredits",
    "total"
  ])
  const cycleRemain = firstNumber(resourceData, [
    "CycleRemainCapacity",
    "cycleRemainCapacity",
    "remainCapacity",
    "remainingCredits",
    "remaining"
  ])
  const cycleUsed = firstNumber(resourceData, [
    "CycleUsedCapacity",
    "cycleUsedCapacity",
    "usedCapacity",
    "usedCredits",
    "used"
  ])
  const cycleReset = firstString(resourceData, [
    "CycleResetTime",
    "cycleResetTime",
    "resetTime",
    "resetAt"
  ])

  if (cycleTotal !== null || cycleRemain !== null) {
    hasData = true
    const t = cycleTotal ?? (cycleRemain ?? 0) + (cycleUsed ?? 0)
    const r = cycleRemain ?? Math.max(0, t - (cycleUsed ?? 0))
    const u = cycleUsed ?? Math.max(0, t - r)
    total += t
    remaining += r
    used += u
    resetAt = cycleReset
    packages.push({
      name: "周期额度",
      type: "cycle",
      total: t,
      remaining: r,
      used: u,
      resetAt: cycleReset,
      expireAt: firstString(resourceData, ["expireAt", "ExpireTime", "endTime"])
    })
  }

  // 解析资源包列表（国内企业/个人包 & 国际版赠送/订阅/加量包）
  const rawList = extractPackages(resourceData)
  for (const item of rawList) {
    if (!item || typeof item !== "object") continue
    const pTotal = firstNumber(item, [
      "CycleTotalCapacity",
      "TotalCapacity",
      "totalCapacity",
      "total",
      "totalCredits",
      "amount"
    ])
    const pRemain = firstNumber(item, [
      "CycleRemainCapacity",
      "RemainCapacity",
      "remainCapacity",
      "remaining",
      "remainingCredits",
      "balance"
    ])
    const pUsed = firstNumber(item, [
      "CycleUsedCapacity",
      "UsedCapacity",
      "usedCapacity",
      "used",
      "usedCredits"
    ])
    if (pTotal === null && pRemain === null) continue
    hasData = true
    const t = pTotal ?? (pRemain ?? 0) + (pUsed ?? 0)
    const r = pRemain ?? Math.max(0, t - (pUsed ?? 0))
    const u = pUsed ?? Math.max(0, t - r)
    total += t
    remaining += r
    used += u
    const pReset = firstString(item, ["CycleResetTime", "resetTime", "resetAt"])
    if (!resetAt && pReset) resetAt = pReset
    packages.push({
      name:
        firstString(item, ["name", "packageName", "PackageName", "title"]) ||
        "资源包",
      type:
        firstString(item, ["type", "packageType", "PackageType", "category"]) ||
        "package",
      total: t,
      remaining: r,
      used: u,
      resetAt: pReset,
      expireAt: firstString(item, [
        "expireAt",
        "expireTime",
        "ExpireTime",
        "endTime"
      ])
    })
  }

  // 回退解析 dosage
  if (!hasData && dosageData) {
    const dTotal = firstNumber(dosageData, [
      "total",
      "totalCredits",
      "limit",
      "quota"
    ])
    const dRemain = firstNumber(dosageData, [
      "remaining",
      "remain",
      "balance",
      "left"
    ])
    const dUsed = firstNumber(dosageData, ["used", "usedCredits", "consumed"])
    if (dTotal !== null || dRemain !== null) {
      hasData = true
      total = dTotal ?? (dRemain ?? 0) + (dUsed ?? 0)
      remaining = dRemain ?? Math.max(0, total - (dUsed ?? 0))
      used = dUsed ?? Math.max(0, total - remaining)
    }
  }

  const percentUsed =
    total > 0 ? Math.min(100, Math.max(0, Math.round((used / total) * 100))) : 0
  const percentRemaining = total > 0 ? 100 - percentUsed : 0
  const isLow = hasData && total > 0 && remaining / total <= 0.15

  return {
    hasData,
    total,
    used,
    remaining,
    percentUsed,
    percentRemaining,
    isLow,
    resetAt,
    fetchedAt,
    packages,
    notifyZh: account?.dosageNotifyZh || "",
    notifyEn: account?.dosageNotifyEn || "",
    lastError: account?.quotaQueryLastError || "",
    lastErrorAt: toNumber(account?.quotaQueryLastErrorAt) || 0
  }
}

export function formatCredits(value) {
  const num = toNumber(value)
  if (num === null) return "—"
  if (Number.isInteger(num)) return num.toLocaleString()
  return num.toLocaleString(undefined, { maximumFractionDigits: 2 })
}
