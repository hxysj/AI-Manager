// Chrome 将函数注入目标文档的扩展隔离世界。
export function directMarker(id, active, leaseMs, approval) {
  const key = "__simoDirectMarker"
  let state = globalThis[key]
  if (!active) {
    if (state?.id === id) state.remove()
    return true
  }
  if (state?.id === id && !state.host.isConnected) return false
  if (state?.id !== id) {
    state?.remove()
    const host = document.createElement("div")
    host.setAttribute("data-simo-control", "")
    host.style.cssText = "all:initial!important;position:fixed!important;right:16px!important;bottom:16px!important;z-index:2147483647!important"
    const root = host.attachShadow({ mode: "closed" })
    const style = document.createElement("style")
    style.textContent = `
      section { max-width:min(320px,calc(100vw - 64px)); padding:12px; color:#e6fffb;
        background:#102f2c; border:1px solid #57cbbd; border-radius:9px;
        box-shadow:0 4px 16px #102f2c55; font:14px/1.5 system-ui,sans-serif }
      button { margin:6px 6px 0 0; cursor:pointer; padding:4px 8px }
      p { margin:5px 0; white-space:pre-wrap; overflow-wrap:anywhere; max-height:175px; overflow:auto }
      [hidden] { display:none }
    `
    const card = document.createElement("section")
    card.setAttribute("aria-label", "SIMO 外部接管")
    const heading = document.createElement("strong")
    heading.textContent = "外部 Agent 正在接管"
    const detail = document.createElement("p")
    detail.setAttribute("aria-live", "polite")
    const notify = (action, extra) => void chrome.runtime.sendMessage({
      type: "simo-direct-control", takeoverId: id, action, ...extra
    }).catch(() => {})
    const button = (text, action) => {
      const element = document.createElement("button")
      element.type = "button"
      element.textContent = text
      element.addEventListener("click", (event) => {
        if (event.isTrusted) action()
      })
      card.append(element)
      return element
    }
    card.append(heading, detail)
    const minimize = button("最小化", () => {
      state.minimized = true
      state.render()
      expand.focus()
    })
    button("停止接管", () => notify("stop"))
    const approve = button("批准", () => notify("approve", { approvalId: state.approval?.id, approved: true }))
    const reject = button("取消操作", () => notify("approve", { approvalId: state.approval?.id, approved: false }))
    const expand = button("接管中", () => {
      state.minimized = false
      state.render()
      minimize.focus()
    })
    root.append(style, card)
    state = {
      id, host,
      render() {
        const { minimized, approval } = this
        for (const element of card.children) element.hidden = minimized
        expand.hidden = !minimized
        expand.textContent = approval ? "接管中 · 待确认" : "接管中"
        detail.hidden = minimized || !approval
        approve.hidden = reject.hidden = detail.hidden
        detail.textContent = approval ?
          `${approval.method === "fill_element" ? "填写" : "点击"} ${approval.label || "目标元素"}\n${approval.url}${approval.text !== undefined ? `\n${JSON.stringify(approval.text)}` : ""}` : ""
      },
      remove() {
        clearTimeout(this.expiry)
        window.removeEventListener("pagehide", onHide)
        host.remove()
        if (globalThis[key] === this) delete globalThis[key]
      }
    }
    const onHide = () => state.remove()
    window.addEventListener("pagehide", onHide, { once: true })
    document.documentElement.append(host)
    globalThis[key] = state
  }
  const changed = state.approval?.id !== approval?.id
  state.approval = approval
  if (changed || !state.expiry) state.render()
  clearTimeout(state.expiry)
  state.expiry = setTimeout(() => state.remove(), leaseMs)
  return state.host.isConnected
}
