// Chrome 将此函数序列化到扩展的隔离世界，所有页面引用只在当前文档有效。
export function pageCommand(method, args = {}) {
  const page = (globalThis.__webGuidePage ||= {
    elements: new Map(),
    picker: null
  })
  if (method === "capture_visibility") {
    page.controlMarker?.style.setProperty(
      "visibility",
      args.hidden ? "hidden" : "visible",
      "important"
    )
    return true
  }
  if (method === "control") {
    // 使用封闭的 Shadow DOM 和穿透样式，提示接管状态而不影响网页交互。
    page.controlRuns ??= new Set()
    if (args.active) page.controlRuns.add(args.runId)
    else page.controlRuns.delete(args.runId)
    if (!page.controlRuns.size) {
      page.controlMarker?.remove()
      page.controlMarker = null
    } else if (!page.controlMarker?.isConnected) {
      const marker = document.createElement("div")
      marker.setAttribute("data-simo-control", "")
      marker.setAttribute("aria-hidden", "true")
      marker.inert = true
      marker.style.cssText =
        "all:initial!important;position:fixed!important;inset:0!important;z-index:2147483646!important;pointer-events:none!important"
      const frame = document.createElement("div")
      frame.style.cssText =
        "position:absolute;inset:0;pointer-events:none;box-shadow:inset 0 0 0 2px #32c7b7"
      const badge = document.createElement("span")
      badge.style.cssText =
        "position:absolute;top:12px;right:12px;max-width:calc(100vw - 24px);padding:6px 11px;border:1px solid #57cbbd;border-radius:7px;background:#102f2c;color:#e6fffb;box-shadow:0 3px 12px #102f2c46;font:13px/1.4 system-ui,sans-serif;letter-spacing:.015em"
      badge.textContent = "SIMO 正在使用此页"
      frame.append(badge)
      marker.attachShadow({ mode: "closed" }).append(frame)
      document.documentElement.append(marker)
      page.controlMarker = marker
      window.addEventListener(
        "pagehide",
        () => {
          marker.remove()
          if (page.controlMarker === marker) {
            page.controlMarker = null
            page.controlRuns.clear()
          }
        },
        { once: true }
      )
    }
    return true
  }
  const clean = (value) =>
    String(value || "")
      .replace(/\s+/g, " ")
      .trim()
  const secret =
    "input[type=password], input[type=hidden], [autocomplete*=password], [autocomplete=one-time-code], [data-private]"
  const textOf = (element) => {
    if (
      element.matches(
        "input, textarea, select, [contenteditable], [role=textbox]"
      )
    )
      return clean(
        element.getAttribute("aria-label") ||
          element.getAttribute("placeholder")
      )
    return clean(element.innerText)
  }
  const source = {
    title: document.title.slice(0, 200),
    url: `${location.origin}${location.pathname}`.slice(0, 1000),
    origin: location.origin,
    hostname: location.hostname.replace(/\.$/, "")
  }
  const visible = (element) =>
    element.getClientRects().length &&
    getComputedStyle(element).visibility === "visible"
  const allowed = (element) => element?.isConnected && !element.closest(secret)
  const describe = (element) => ({
    tag: element.localName,
    label: clean(
      element.getAttribute("aria-label") ||
        textOf(element) ||
        element.getAttribute("alt")
    ).slice(0, 160)
  })
  const remember = (element) => {
    if (page.elements.size >= 300)
      page.elements.delete(page.elements.keys().next().value)
    const elementId = crypto.randomUUID()
    page.elements.set(elementId, element)
    return { elementId, ...describe(element) }
  }
  const safeText = (root) => {
    const nodes = document.createTreeWalker(root, NodeFilter.SHOW_TEXT)
    const output = []
    let length = 0
    while (nodes.nextNode() && length < 80_000) {
      const parent = nodes.currentNode.parentElement
      if (
        !parent ||
        parent.closest(
          `${secret}, input, textarea, select, [contenteditable], [role=textbox], script, style, noscript, [hidden], [aria-hidden=true]`
        ) ||
        !visible(parent)
      )
        continue
      const text = clean(nodes.currentNode.textContent).slice(
        0,
        80_000 - length
      )
      if (text) {
        output.push(text)
        length += text.length + 1
      }
    }
    return output.join("\n")
  }
  if (method === "bind") return source
  if (method === "cancel_pick") {
    page.picker?.()
    return null
  }
  if (method === "pick") {
    page.picker?.()
    return new Promise((resolve) => {
      const overlay = document.createElement("div")
      const highlight = document.createElement("div")
      const label = document.createElement("div")
      overlay.style.cssText =
        "position:fixed;inset:0;z-index:2147483647;cursor:crosshair"
      highlight.style.cssText =
        "position:fixed;pointer-events:none;border:2px solid #228580;background:#2ba39a26;box-sizing:border-box;border-radius:3px"
      label.style.cssText =
        "position:fixed;pointer-events:none;top:8px;left:8px;padding:5px 8px;border-radius:5px;background:#174c48;color:#fff;font:12px/1.5 sans-serif;max-width:min(360px,90vw);white-space:nowrap;overflow:hidden;text-overflow:ellipsis"
      label.textContent = "移动鼠标高亮元素，点击选取，Esc 取消"
      overlay.append(highlight, label)
      document.documentElement.append(overlay)
      const targetAt = (event) =>
        document
          .elementsFromPoint(event.clientX, event.clientY)
          .find((element) => element !== overlay && !overlay.contains(element))
      const finish = (selection) => {
        overlay.remove()
        window.removeEventListener("keydown", onKey, true)
        window.removeEventListener("pagehide", cancel)
        page.picker = null
        resolve(selection)
      }
      const cancel = () => finish(null)
      const onKey = (event) => {
        if (event.key === "Escape") {
          event.preventDefault()
          event.stopImmediatePropagation()
          cancel()
        }
      }
      overlay.addEventListener("pointermove", (event) => {
        const element = targetAt(event)
        if (!allowed(element)) {
          highlight.style.display = "none"
          label.textContent = "此元素不可选取"
          return
        }
        const rect = element.getBoundingClientRect()
        const info = describe(element)
        Object.assign(highlight.style, {
          display: "",
          left: `${rect.left}px`,
          top: `${rect.top}px`,
          width: `${rect.width}px`,
          height: `${rect.height}px`
        })
        label.textContent = info.label
          ? `${info.tag} · ${info.label}`
          : info.tag
      })
      overlay.addEventListener(
        "click",
        (event) => {
          event.preventDefault()
          event.stopImmediatePropagation()
          const element = targetAt(event)
          if (allowed(element)) finish(remember(element))
        },
        true
      )
      window.addEventListener("keydown", onKey, true)
      window.addEventListener("pagehide", cancel, { once: true })
      page.picker = cancel
    })
  }
  if (method === "inspect_page") {
    const elements = []
    for (const element of document.querySelectorAll(
      "a[href], button, input, textarea, select, summary, [role=button]"
    )) {
      if (allowed(element) && visible(element)) elements.push(remember(element))
      if (elements.length === 35) break
    }
    return { ...source, elements }
  }
  if (method === "scroll_page") {
    window.scrollBy(
      0,
      Math.round(innerHeight * (args.direction === "up" ? -0.8 : 0.8))
    )
    return { ...source, scrollY }
  }
  const element = args.elementId ? page.elements.get(args.elementId) : null
  if (args.elementId && (!allowed(element) || !visible(element)))
    throw new Error("页面元素已变化，请重新点选或检查页面")
  if (method === "read_page") {
    const text = safeText(
      element || document.querySelector("main, [role=main]") || document.body
    )
    const offset =
      Number.isInteger(args.offset) && args.offset >= 0 ? args.offset : 0
    const selected = getSelection()
    return {
      ...source,
      ...(element ? describe(element) : {}),
      text: text.slice(offset, offset + 7000),
      selection:
        !element &&
        allowed(selected?.anchorNode?.parentElement) &&
        allowed(selected?.focusNode?.parentElement) &&
        !selected?.anchorNode?.parentElement?.closest(
          "[contenteditable], [role=textbox]"
        )
          ? String(selected).slice(0, 1500)
          : "",
      nextOffset: offset + 7000 < text.length ? offset + 7000 : null
    }
  }
  if (!element || element.matches(":disabled"))
    throw new Error("找不到可操作的页面元素")
  // 表单填写限于普通文本控件，值不会从表单中读取或返回。
  if (
    method === "fill_element" &&
    !element.matches(
      "textarea, input:is([type=text], [type=search], [type=email], [type=tel], [type=url], :not([type]))"
    )
  )
    throw new Error("此元素不支持填写")
  if (!args.confirmed) return describe(element)
  if (method === "click_element") {
    if (typeof element.click !== "function") throw new Error("此元素不支持点击")
    element.click()
  } else if (method === "fill_element") {
    const prototype =
      element.localName === "textarea"
        ? HTMLTextAreaElement.prototype
        : HTMLInputElement.prototype
    Object.getOwnPropertyDescriptor(prototype, "value").set.call(
      element,
      args.text
    )
    element.dispatchEvent(new Event("input", { bubbles: true }))
    element.dispatchEvent(new Event("change", { bubbles: true }))
  } else {
    throw new Error("未知网页操作")
  }
  return { ...source, actionDispatched: true }
}
