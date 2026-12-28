function toNumber(value) {
  if (typeof value === "number" && Number.isFinite(value)) return value
  if (typeof value === "string" && value.trim() !== "") {
    const parsed = Number(value.trim())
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

function isExpired(item) {
  const expireStr = firstString(item, [
    "ExpireTime",
    "expireTime",
    "expireAt",
    "EndTime",
    "endTime"
  ])
  if (!expireStr) return false
  const ms = Date.parse(expireStr.replace(" ", "T"))
  return Number.isFinite(ms) && ms < Date.now()
}

const TOTAL_KEYS = [
  "CycleTotalCapacity",
  "cycleTotalCapacity",
  "CycleCapacitySize",
  "cycleCapacitySize",
  "TotalCapacity",
  "totalCapacity",
  "CapacitySize",
  "capacitySize",
  "totalCredits",
  "total"
]

const REMAIN_KEYS = [
  "SlicePeriodCapacityRemainPrecise",
  "CycleRemainCapacity",
  "cycleRemainCapacity",
  "CycleCapacityRemain",
  "cycleCapacityRemain",
  "RemainCapacity",
  "remainCapacity",
  "CapacityRemain",
  "capacityRemain",
  "remainingCredits",
  "remainCredits",
  "remaining",
  "remain",
  "balance"
]

const USED_KEYS = [
  "CycleUsedCapacity",
  "cycleUsedCapacity",
  "CycleCapacityUsed",
  "cycleCapacityUsed",
  "UsedCapacity",
  "usedCapacity",
  "CapacityUsed",
  "capacityUsed",
  "usedCredits",
  "used"
]

const RESET_KEYS = [
  "CycleResetTime",
  "cycleResetTime",
  "CycleEndTime",
  "resetTime",
  "resetAt"
]

const EXPIRE_KEYS = [
  "ExpireTime",
  "expireTime",
  "expireAt",
  "EndTime",
  "endTime"
]

function buildPackageDetail(item, idx = 0) {
  const rawTotal = firstNumber(item, TOTAL_KEYS)
  const rawRemain = firstNumber(item, REMAIN_KEYS)
  const remaining =
    rawRemain !== null ? Math.max(0, Math.round(rawRemain * 100) / 100) : null
  // 若上游返回的 total < remaining（例如奖励/结转包），不展示失真比例。
  const total =
    rawTotal !== null &&
    remaining !== null &&
    rawTotal >= remaining &&
    rawTotal > 0
      ? Math.round(rawTotal * 100) / 100
      : rawTotal !== null && rawTotal > 0 && remaining === null
        ? Math.round(rawTotal * 100) / 100
        : null
  const used =
    total !== null && remaining !== null
      ? Math.max(0, Math.round((total - remaining) * 100) / 100)
      : firstNumber(item, USED_KEYS)
  const percentRemaining =
    total !== null && total > 0 && remaining !== null
      ? Math.min(100, Math.max(0, Math.round((remaining / total) * 100)))
      : null
  const expired = isExpired(item)
  const isLow = percentRemaining !== null ? percentRemaining <= 15 : false

  return {
    key:
      firstString(item, [
        "ResourceId",
        "resourceId",
        "id",
        "PackageCode",
        "packageCode"
      ]) || `pkg-${idx}`,
    name:
      firstString(item, [
        "PackageName",
        "packageName",
        "PackageCode",
        "packageCode",
        "name",
        "title"
      ]) || "积分包",
    type:
      firstString(item, [
        "PackageType",
        "packageType",
        "PackageCode",
        "type",
        "category"
      ]) || "package",
    total,
    remaining: remaining ?? 0,
    hasRemaining: remaining !== null,
    used,
    percentRemaining,
    isLow,
    expired,
    resetAt: firstString(item, RESET_KEYS),
    expireAt: firstString(item, EXPIRE_KEYS)
  }
}

/**
 * 按 Cockpit 规范解析 WorkBuddy 额度：
 * 1. 企业账号：使用 limit_num / limitNum - used_num / usedNum / credit；上限 -1 为不限量。
 * 2. 个人账号：优先汇总 quotaRaw.userResource.data.resourceSummary.Packages[].CycleRemainCapacity（汇总完整时不重复加明细）；
 *    汇总为空或任一条缺失有效剩余量时，回退使用 quotaRaw.userResource.data.resources（优先 SlicePeriodCapacityRemainPrecise）。
 * 3. 每个包的明细同时保留 resetAt / expireAt 与独立的 remaining / total / percentRemaining。
 */
export function parseWorkBuddyQuota(account) {
  const quotaRaw = account?.quotaRaw || {}
  const fetchedAt = toNumber(quotaRaw.fetchedAt) || 0
  const partialErrors = Array.isArray(quotaRaw.partialErrors)
    ? quotaRaw.partialErrors
    : []
  const lastError = account?.quotaQueryLastError || ""
  const lastErrorAt = toNumber(account?.quotaQueryLastErrorAt) || 0
  const notifyZh = account?.dosageNotifyZh || ""
  const notifyEn = account?.dosageNotifyEn || ""

  // 1. 企业账号逻辑
  const entNode =
    quotaRaw.enterpriseUsage?.data ||
    quotaRaw.enterpriseUsage ||
    (account?.isEnterprise
      ? account?.usageRaw?.data || account?.usageRaw
      : null)
  if (entNode && typeof entNode === "object") {
    const limit = firstNumber(entNode, ["limit_num", "limitNum"])
    const used = firstNumber(entNode, ["used_num", "usedNum", "credit"])
    if (limit !== null) {
      if (limit === -1) {
        return {
          hasData: true,
          unlimited: true,
          source: "enterprise",
          total: null,
          used: used ?? 0,
          remaining: null,
          percentUsed: 0,
          percentRemaining: 100,
          isLow: false,
          resetAt: "",
          fetchedAt,
          packages: [],
          activePackages: [],
          partialErrors,
          notifyZh,
          notifyEn,
          lastError,
          lastErrorAt
        }
      }
      const u = Math.max(0, used ?? 0)
      const r = Math.max(0, limit - u)
      const pctUsed =
        limit > 0 ? Math.min(100, Math.round((u / limit) * 100)) : 0
      return {
        hasData: true,
        unlimited: false,
        source: "enterprise",
        total: limit,
        used: u,
        remaining: r,
        percentUsed: pctUsed,
        percentRemaining: limit > 0 ? 100 - pctUsed : 0,
        isLow: limit > 0 && r / limit <= 0.15,
        resetAt: "",
        fetchedAt,
        packages: [],
        activePackages: [],
        partialErrors,
        notifyZh,
        notifyEn,
        lastError,
        lastErrorAt
      }
    }
  }

  // 2. 个人账号逻辑
  const urData = quotaRaw.userResource?.data || quotaRaw.userResource || null
  const summaryNode = urData?.resourceSummary || urData
  const summaryPackages = Array.isArray(summaryNode?.Packages)
    ? summaryNode.Packages
    : Array.isArray(summaryNode?.packages)
      ? summaryNode.packages
      : []
  const resources = Array.isArray(urData?.resources)
    ? urData.resources
    : Array.isArray(urData?.Resources)
      ? urData.Resources
      : []

  const packageDetails = (resources.length ? resources : summaryPackages).map(
    buildPackageDetail
  )
  // 卡片上优先展示未过期的包，且若存在多个包则跳过 0 额度的空包以保持整洁。
  const nonExpired = packageDetails.filter((p) => !p.expired)
  const activePackages = nonExpired.filter(
    (p) => p.remaining > 0 || p.resetAt || p.expireAt
  )

  // 规则：仅当汇总非空且每条都有有效 CycleRemainCapacity 时，采用汇总求和（绝不重复加明细）。
  if (summaryPackages.length > 0) {
    const parsedRemains = summaryPackages.map((p) =>
      toNumber(p?.CycleRemainCapacity ?? p?.cycleRemainCapacity)
    )
    const allValid = parsedRemains.every((v) => v !== null)
    if (allValid) {
      const remaining =
        Math.round(
          parsedRemains.reduce((sum, v) => sum + Math.max(0, v), 0) * 100
        ) / 100
      const parsedTotals = summaryPackages.map((p) =>
        firstNumber(p, [
          "CycleTotalCapacity",
          "cycleTotalCapacity",
          "CycleCapacitySize"
        ])
      )
      const hasAllTotals = parsedTotals.every((v) => v !== null)
      const rawTotal = hasAllTotals
        ? Math.round(
            parsedTotals.reduce((sum, v) => sum + Math.max(0, v), 0) * 100
          ) / 100
        : null
      const total =
        rawTotal !== null && rawTotal >= remaining && rawTotal > 0
          ? rawTotal
          : null
      const used =
        total !== null
          ? Math.max(0, Math.round((total - remaining) * 100) / 100)
          : null
      const pctUsed =
        total !== null && total > 0
          ? Math.min(100, Math.max(0, Math.round((used / total) * 100)))
          : 0
      const resetAt =
        summaryPackages.map((p) => firstString(p, RESET_KEYS)).find(Boolean) ||
        packageDetails.map((d) => d.resetAt).find(Boolean) ||
        ""

      return {
        hasData: true,
        unlimited: false,
        source: "summary",
        total,
        used,
        remaining,
        percentUsed: pctUsed,
        percentRemaining: total !== null && total > 0 ? 100 - pctUsed : null,
        isLow: total !== null && total > 0 && remaining / total <= 0.15,
        resetAt,
        fetchedAt,
        packages: packageDetails,
        activePackages: activePackages.length ? activePackages : packageDetails,
        partialErrors,
        notifyZh,
        notifyEn,
        lastError,
        lastErrorAt
      }
    }
  }

  // 回退：汇总为空或存在无效剩余量时，改用有效未过期明细计算。
  const validResources = resources.filter((item) => {
    if (!item || typeof item !== "object" || isExpired(item)) return false
    return firstNumber(item, REMAIN_KEYS) !== null
  })
  if (validResources.length > 0) {
    let remaining = 0
    let totalSum = 0
    let hasAllTotals = true
    let resetAt = ""
    for (const item of validResources) {
      const r = Math.max(0, firstNumber(item, REMAIN_KEYS))
      remaining += r
      const t = firstNumber(item, TOTAL_KEYS)
      if (t !== null) totalSum += Math.max(0, t)
      else hasAllTotals = false
      if (!resetAt) {
        resetAt = firstString(item, RESET_KEYS)
      }
    }
    remaining = Math.round(remaining * 100) / 100
    totalSum = Math.round(totalSum * 100) / 100
    const total =
      hasAllTotals && totalSum >= remaining && totalSum > 0 ? totalSum : null
    const used =
      total !== null
        ? Math.max(0, Math.round((total - remaining) * 100) / 100)
        : null
    const pctUsed =
      total !== null && total > 0
        ? Math.min(100, Math.max(0, Math.round((used / total) * 100)))
        : 0
    return {
      hasData: true,
      unlimited: false,
      source: "resources",
      total,
      used,
      remaining,
      percentUsed: pctUsed,
      percentRemaining: total !== null && total > 0 ? 100 - pctUsed : null,
      isLow: total !== null && total > 0 && remaining / total <= 0.15,
      resetAt,
      fetchedAt,
      packages: packageDetails,
      activePackages: activePackages.length ? activePackages : packageDetails,
      partialErrors,
      notifyZh,
      notifyEn,
      lastError,
      lastErrorAt
    }
  }

  // 3. 兼容旧版简单结构
  const directTotal = firstNumber(urData, TOTAL_KEYS)
  const directRemain = firstNumber(urData, REMAIN_KEYS)
  if (directTotal !== null || directRemain !== null) {
    const r = Math.max(0, directRemain ?? 0)
    const t =
      directTotal !== null && directTotal >= r && directTotal > 0
        ? directTotal
        : null
    const u = t !== null ? Math.max(0, t - r) : null
    const pctUsed =
      t !== null && t > 0
        ? Math.min(100, Math.max(0, Math.round((u / t) * 100)))
        : 0
    return {
      hasData: true,
      unlimited: false,
      source: "direct",
      total: t,
      used: u,
      remaining: r,
      percentUsed: pctUsed,
      percentRemaining: t !== null && t > 0 ? 100 - pctUsed : null,
      isLow: t !== null && t > 0 && r / t <= 0.15,
      resetAt: firstString(urData, RESET_KEYS),
      fetchedAt,
      packages: packageDetails,
      activePackages: activePackages.length ? activePackages : packageDetails,
      partialErrors,
      notifyZh,
      notifyEn,
      lastError,
      lastErrorAt
    }
  }

  return {
    hasData: false,
    unlimited: false,
    source: "unknown",
    total: null,
    used: null,
    remaining: null,
    percentUsed: 0,
    percentRemaining: null,
    isLow: false,
    resetAt: "",
    fetchedAt,
    packages: packageDetails,
    activePackages: [],
    partialErrors,
    notifyZh,
    notifyEn,
    lastError,
    lastErrorAt
  }
}

export function formatCredits(value) {
  const num = toNumber(value)
  if (num === null) return "—"
  if (Number.isInteger(num)) return num.toLocaleString()
  return num.toLocaleString(undefined, { maximumFractionDigits: 2 })
}
