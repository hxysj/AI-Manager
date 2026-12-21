function parseVersion(raw) {
  const text = String(raw || "")
    .trim()
    .replace(/^v/i, "")
    .split("+")[0]
  const dashIndex = text.indexOf("-")
  const core = dashIndex >= 0 ? text.slice(0, dashIndex) : text
  const pre = dashIndex >= 0 ? text.slice(dashIndex + 1) : ""
  const parts = core.split(".").map((part) => {
    const value = Number.parseInt(part, 10)
    return Number.isFinite(value) && value > 0 ? value : 0
  })
  return { parts, pre }
}

function comparePrerelease(a, b) {
  if (!a && !b) return 0
  // 同版本号下，正式版高于预发布版
  if (!a) return 1
  if (!b) return -1
  const left = a.split(".")
  const right = b.split(".")
  const length = Math.max(left.length, right.length)
  for (let i = 0; i < length; i++) {
    const x = left[i]
    const y = right[i]
    if (x === undefined) return -1
    if (y === undefined) return 1
    if (x === y) continue
    const nx = /^\d+$/.test(x) ? Number(x) : null
    const ny = /^\d+$/.test(y) ? Number(y) : null
    if (nx !== null && ny !== null) return nx > ny ? 1 : -1
    if (nx !== null) return -1
    if (ny !== null) return 1
    return x > y ? 1 : -1
  }
  return 0
}

/**
 * 按 semver 语义比较两个版本号：a > b 返回 1，a === b 返回 0，a < b 返回 -1。
 */
export function compareVersions(a, b) {
  const left = parseVersion(a)
  const right = parseVersion(b)
  const length = Math.max(left.parts.length, right.parts.length)
  for (let i = 0; i < length; i++) {
    const x = left.parts[i] || 0
    const y = right.parts[i] || 0
    if (x !== y) return x > y ? 1 : -1
  }
  return comparePrerelease(left.pre, right.pre)
}

/**
 * 目标版本是否严格高于当前版本（仅更高才算可更新，降级或相同都不算）。
 */
export function isNewerVersion(candidate, current) {
  if (!candidate || !current) return false
  return compareVersions(candidate, current) > 0
}
