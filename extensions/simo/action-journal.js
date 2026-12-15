const key = "simoActionJournal"
const active = new Set()
let writes = Promise.resolve()

// 账本只记录操作方法、站点、时刻和结算状态，供断线后核对。
function withJournal(page, operation) {
  const job = writes.then(async () => {
    const storage = page.incognito
      ? chrome.storage.session
      : chrome.storage.local
    const entries = (await storage.get(key))[key] ?? []
    let recovered = false
    for (const item of entries) {
      if (item.state === "dispatched" && !active.has(item.id)) {
        item.state = "unknown"
        item.updatedAt = Date.now()
        recovered = true
      }
    }
    if (recovered) await storage.set({ [key]: entries })
    const result = operation(entries)
    if (result.write) await storage.set({ [key]: entries })
    return result.value
  })
  writes = job.catch(() => {})
  return job
}

export async function beginAction(page, id, method) {
  if (active.has(id)) throw new Error("该网页操作已在执行")
  active.add(id)
  try {
    return await withJournal(page, (entries) => {
      if (entries.some((item) => item.id === id))
        throw new Error("该网页操作已有凭据，请查看操作记录")
      if (
        entries.some(
          (item) =>
            item.origin === page.origin &&
            (item.state === "unknown" ||
              (item.state === "dispatched" && item.tabId === page.tabId))
        )
      )
        throw new Error("本站有尚未核对的网页操作，请先查看操作记录")
      const now = Date.now()
      const receipt = {
        id,
        method,
        origin: page.origin,
        tabId: page.tabId,
        state: "dispatched",
        createdAt: now,
        updatedAt: now
      }
      while (entries.length >= 200) {
        const removable = entries.findIndex(
          (item) => item.state === "settled" || item.state === "reconciled"
        )
        if (removable < 0)
          throw new Error("网页操作记录已满，请先核对未确认操作")
        entries.splice(removable, 1)
      }
      entries.push(receipt)
      return { write: true, value: receipt }
    })
  } catch (error) {
    active.delete(id)
    throw error
  }
}

export async function settleAction(page, id, state) {
  try {
    return await withJournal(page, (entries) => {
      const receipt = entries.find((item) => item.id === id)
      if (!receipt || receipt.state !== "dispatched")
        throw new Error("无法结算网页操作记录")
      receipt.state = state
      receipt.updatedAt = Date.now()
      return { write: true, value: receipt }
    })
  } finally {
    active.delete(id)
  }
}

export function listActions(page) {
  return withJournal(page, (entries) => ({
    value: entries
      .filter((item) => item.origin === page.origin)
      .slice(-20)
      .reverse()
  }))
}

export function findAction(page, id) {
  return withJournal(page, (entries) => ({
    value: entries.find((item) => item.id === id && item.origin === page.origin)
  }))
}

export function reconcileAction(page, receiptId) {
  return withJournal(page, (entries) => {
    const receipt = entries.find(
      (item) => item.id === receiptId && item.origin === page.origin
    )
    if (receipt?.state !== "unknown")
      throw new Error("本站没有这条待核对的网页操作")
    receipt.state = "reconciled"
    receipt.updatedAt = Date.now()
    return { write: true, value: receipt }
  })
}
