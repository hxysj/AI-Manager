let opening

function openCouncilRecords() {
  if (!opening) {
    opening = new Promise((resolve, reject) => {
      const request = indexedDB.open("zhishu-council", 1)
      request.onupgradeneeded = () =>
        request.result.createObjectStore("records", { keyPath: "id" })
      request.onsuccess = () => resolve(request.result)
      request.onerror = () => reject(request.error)
    }).catch((error) => {
      opening = undefined
      throw error
    })
  }
  return opening
}

// 按议题分别保存，组合换版和多轮发言可以归档到同一条完整记录。
export async function saveCouncilRecord(record, previousVersion) {
  const database = await openCouncilRecords()
  return new Promise((resolve, reject) => {
    const transaction = database.transaction("records", "readwrite")
    const store = transaction.objectStore("records")
    const lookup = store.get(record.id)
    lookup.onsuccess = () => {
      // 同一议题在两个窗口编辑时，较早的快照不能覆盖另一个窗口的记录。
      if ((lookup.result?.storageVersion || 0) !== previousVersion) {
        reject(new Error("此议题已在另一个窗口更新。"))
        transaction.abort()
        return
      }
      store.put(record)
    }
    transaction.oncomplete = () => resolve()
    transaction.onabort = () => reject(transaction.error)
  })
}

export async function deleteCouncilRecord(id, storageVersion) {
  const database = await openCouncilRecords()
  return new Promise((resolve, reject) => {
    const transaction = database.transaction("records", "readwrite")
    const store = transaction.objectStore("records")
    const lookup = store.get(id)
    lookup.onsuccess = () => {
      const record = lookup.result
      if (!record) return
      // 在同一事务检查版本，避免删除另一个窗口刚保存的记录。
      if ((record.storageVersion || 0) !== storageVersion) {
        reject(new Error("此议题已在另一个窗口更新，请重新打开智枢后再删除。"))
        transaction.abort()
        return
      }
      store.delete(id)
    }
    transaction.oncomplete = () => resolve()
    transaction.onabort = () => reject(transaction.error)
  })
}

export async function loadCouncilRecords() {
  const database = await openCouncilRecords()
  return new Promise((resolve, reject) => {
    const request = database
      .transaction("records")
      .objectStore("records")
      .getAll()
    request.onsuccess = () =>
      resolve(request.result.sort((a, b) => b.updatedAt - a.updatedAt))
    request.onerror = () => reject(request.error)
  })
}
