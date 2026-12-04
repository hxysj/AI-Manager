// 在已授权文档的隔离世界中复用点选器保存的元素引用。
export function pageTool(method, args) {
  const state = globalThis.__webGuidePage
  if (!state) throw new Error("页面授权已失效")
  const privateNodes =
    'input[type=password],input[type=hidden],[autocomplete*="password"],[autocomplete="one-time-code"],[data-private]'
  const visible = (element) =>
    element instanceof Element &&
    element.isConnected &&
    !element.closest(privateNodes) &&
    element.getClientRects().length > 0 &&
    getComputedStyle(element).visibility === "visible"
  const text = (value) =>
    String(value || "")
      .replace(/\s+/g, " ")
      .trim()
  const label = (element) =>
    text(
      element.getAttribute("aria-label") ||
        element.getAttribute("placeholder") ||
        (!element.matches("input,textarea,select,[contenteditable]") &&
          element.innerText)
    ).slice(0, 160)
  const describe = (element) => ({
    tag: element.localName,
    label: label(element)
  })
  const source = {
    title: document.title.slice(0, 200),
    url: `${location.origin}${location.pathname}`.slice(0, 1000)
  }
  const resolve = (target) => {
    if (!target) return null
    let element
    if (target.ref) element = state.elements.get(target.ref)
    else if (target.selector) {
      const matches = document.querySelectorAll(target.selector)
      if (matches.length === 1) element = matches[0]
    } else if (target.xpath) {
      const matches = document.evaluate(
        target.xpath,
        document,
        null,
        XPathResult.ORDERED_NODE_SNAPSHOT_TYPE
      )
      if (matches.snapshotLength === 1) element = matches.snapshotItem(0)
    } else if (Number.isFinite(target.x) && Number.isFinite(target.y))
      element = document.elementFromPoint(target.x, target.y)
    if (!visible(element)) throw new Error("页面元素已失效、不唯一或不可见")
    return element
  }
  const remember = (element) => {
    const ref = crypto.randomUUID()
    if (state.elements.size >= 300)
      state.elements.delete(state.elements.keys().next().value)
    state.elements.set(ref, element)
    return ref
  }
  const rectOf = (element) => {
    const { x, y, width, height } = element.getBoundingClientRect()
    return { x, y, width, height }
  }
  const xpathOf = (element) => {
    const parts = []
    for (let node = element; node; node = node.parentElement) {
      const peers = [...(node.parentElement?.children || [node])].filter(
        (item) => item.localName === node.localName
      )
      parts.unshift(`${node.localName}[${peers.indexOf(node) + 1}]`)
    }
    return `/${parts.join("/")}`
  }
  const root = document.querySelector("main, [role=main]") || document.body
  const excluded = `${privateNodes},input,textarea,select,[contenteditable],script,style,noscript,[hidden],[aria-hidden=true]`
  const visibleText = (element) => {
    const walker = document.createTreeWalker(element, NodeFilter.SHOW_TEXT)
    let result = ""
    while (result.length < 80_000 && walker.nextNode()) {
      const node = walker.currentNode
      if (
        visible(node.parentElement) &&
        !node.parentElement.closest(excluded)
      ) {
        const content = text(node.nodeValue)
        if (content) result += `${content.slice(0, 80_000 - result.length)}\n`
      }
    }
    return result.trimEnd()
  }
  const scroller = document.scrollingElement
  if (method === "observe_page") {
    let target
    try {
      target = resolve(args.target)
    } catch {
      // 动作可能移除原先的元素，继续记录页面状态。
    }
    const elements = Array.from(
      document.querySelectorAll(
        "h1,h2,dialog,[role=dialog],[role=alert],[role=status],[aria-expanded],[aria-selected],button,a[href]"
      )
    )
      .filter(visible)
      .slice(0, 35)
      .map((node) => ({
        tag: node.localName,
        label: label(node),
        expanded: node.getAttribute("aria-expanded"),
        selected: node.getAttribute("aria-selected")
      }))
    let matches = null
    if (target && args.action === "fill_element") {
      const value = target.isContentEditable ? target.textContent : target.value
      matches =
        args.clear === false ? value?.endsWith(args.text) : value === args.text
    }
    if (target instanceof HTMLSelectElement && args.action === "select_option")
      matches =
        JSON.stringify(
          Array.from(target.selectedOptions, (option) => option.value).sort()
        ) === JSON.stringify([...args.values].sort())
    return {
      ...source,
      elements,
      matches,
      text: visibleText(root).slice(0, 3500)
    }
  }
  if (method === "inspect_page") {
    const nodes = [
      ...document.querySelectorAll(
        "a[href],button,input,textarea,select,summary,[role=button],[contenteditable=true]"
      )
    ].filter(visible)
    const elements = nodes.slice(0, 35).map((element) => {
      const rect = rectOf(element)
      return {
        ref: remember(element),
        tag: element.localName,
        name: label(element),
        role: element.getAttribute("role") || element.localName,
        selector: element.id ? `#${CSS.escape(element.id)}` : null,
        xpath: xpathOf(element),
        rect,
        disabled: element.matches(":disabled,[aria-disabled=true]"),
        checked: element.matches(":checked"),
        attributes: Object.fromEntries(
          ["type", "role", "aria-label"]
            .filter((key) => element.hasAttribute(key))
            .map((key) => [key, element.getAttribute(key).slice(0, 160)])
        ),
        ...(element instanceof HTMLSelectElement
          ? {
              options: [...element.options].slice(0, 40).map((option) => ({
                value: option.value.slice(0, 100),
                label: option.label.slice(0, 100),
                selected: option.selected,
                disabled: option.disabled
              }))
            }
          : {}),
        inViewport:
          rect.x + rect.width > 0 &&
          rect.y + rect.height > 0 &&
          rect.x < innerWidth &&
          rect.y < innerHeight,
        scrollable:
          element.scrollWidth > element.clientWidth ||
          element.scrollHeight > element.clientHeight
      }
    })
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT)
    let html = ""
    while (html.length < 12_000 && walker.nextNode()) {
      const element = walker.currentNode
      if (
        !visible(element) ||
        element.closest(excluded) ||
        !element.matches("h1,h2,h3,h4,p,li,td,th,caption,button,a")
      )
        continue
      const tag = element.localName
      const content = visibleText(element)
        .slice(0, 800)
        .replaceAll("&", "&amp;")
        .replaceAll("<", "&lt;")
        .replaceAll(">", "&gt;")
      if (content) html += `<${tag}>${content}</${tag}>\n`
    }
    const body = visibleText(root)
    return {
      ...source,
      elements,
      elementsTruncated: nodes.length > elements.length,
      loading: document.readyState !== "complete",
      text: body.slice(0, 7000),
      truncated: body.length > 7000,
      html: html.slice(0, 12_000),
      htmlLength: html.length,
      htmlTruncated: html.length >= 12_000,
      viewport: { width: innerWidth, height: innerHeight },
      scroll: {
        x: scrollX,
        y: scrollY,
        width: scroller.scrollWidth,
        height: scroller.scrollHeight
      },
      frames: [...document.querySelectorAll("iframe")]
        .slice(0, 15)
        .map((frame) => ({
          rect: rectOf(frame),
          accessible: Boolean(frame.contentDocument)
        }))
    }
  }
  if (method === "read_page") {
    const element = resolve(
      args.elementId
        ? { ref: args.elementId }
        : args.selector
          ? { selector: args.selector }
          : null
    )
    const body = visibleText(element || root)
    const offset = Math.max(0, args.offset || 0)
    const length = Math.min(32000, args.maxLength || 7000)
    const selection = getSelection()
    const anchor = selection?.anchorNode?.parentElement
    const focus = selection?.focusNode?.parentElement
    return {
      ...source,
      ...(element ? describe(element) : {}),
      text: body.slice(offset, offset + length),
      offset,
      selection:
        !element &&
        visible(anchor) &&
        visible(focus) &&
        !anchor.closest(excluded) &&
        !focus.closest(excluded)
          ? String(selection).slice(0, 1500)
          : "",
      nextOffset: offset + length < body.length ? offset + length : null,
      totalLength: body.length
    }
  }
  if (method === "wait_for_page") {
    if (!args.state || args.state === "loaded")
      return document.readyState === "complete"
    if (!args.selector) throw new Error("等待元素时请提供 CSS 选择器")
    const found = [...document.querySelectorAll(args.selector)].some(visible)
    return args.state === "visible" ? found : !found
  }
  if (method === "inspect_network") {
    state.network ||= { records: new Map(), sequence: 0, dropped: 0 }
    const log = state.network
    for (const entry of performance.getEntriesByType("resource")) {
      const url = new URL(entry.name)
      if (url.origin !== location.origin || log.records.has(entry)) continue
      log.records.set(entry, {
        sequence: ++log.sequence,
        url: `${url.origin}${url.pathname}`,
        resourceType: entry.initiatorType,
        durationMs: Math.round(entry.duration),
        response: entry.responseStatus
          ? { status: entry.responseStatus }
          : undefined
      })
    }
    while (log.records.size > 250) {
      log.records.delete(log.records.keys().next().value)
      log.dropped++
    }
    const requests = args.clear
      ? []
      : [...log.records.values()]
          .filter((item) => item.sequence > (args.since || 0))
          .slice(0, args.limit || 50)
    return {
      ...source,
      requests,
      capturedAt: Date.now(),
      bodiesAvailable: false,
      dropped: log.dropped,
      nextSince: args.clear
        ? log.sequence
        : requests.at(-1)?.sequence || args.since || 0
    }
  }
  if (method === "scroll_page") {
    const scrollable = resolve(args.target) || scroller
    const distance = Math.min(20000, args.pixels || 600)
    const offsets = {
      up: [0, -distance],
      down: [0, distance],
      left: [-distance, 0],
      right: [distance, 0]
    }
    if (method === "scroll_page" && offsets[args.direction])
      scrollable.scrollBy(...offsets[args.direction])
    else
      scrollable.scrollTo(
        scrollable.scrollLeft,
        args.direction === "top" ? 0 : scrollable.scrollHeight
      )
    return { ...source, x: scrollable.scrollLeft, y: scrollable.scrollTop }
  }
  const element =
    resolve(method === "drag_element" ? args.from : args.target) ||
    (method === "press_key" ? document.activeElement : null)
  if (!visible(element) || element.matches(":disabled,[aria-disabled=true]"))
    throw new Error("元素不可操作")
  const destination = method === "drag_element" ? resolve(args.to) : null
  if (
    method === "fill_element" &&
    !element.matches(
      "textarea:not([readonly]),input:is([type=text],[type=search],[type=email],[type=tel],[type=url],:not([type])):not([readonly]),[contenteditable=true]"
    )
  )
    throw new Error("不支持填写此元素")
  if (method === "select_option" && !(element instanceof HTMLSelectElement))
    throw new Error("此元素不是原生下拉框")
  if (method !== "hover_element" && !args.confirmed)
    return {
      ...describe(element),
      ref: remember(element),
      ...(destination
        ? { to: label(destination), toRef: remember(destination) }
        : {})
    }
  if (method === "hover_element") {
    for (const type of ["mouseover", "mouseenter", "mousemove"])
      element.dispatchEvent(
        new MouseEvent(type, { bubbles: type !== "mouseenter" })
      )
  } else if (method === "click_element") {
    element.scrollIntoView({ block: "center", inline: "center" })
    const rect = rectOf(element)
    const hit = document.elementFromPoint(
      rect.x + rect.width / 2,
      rect.y + rect.height / 2
    )
    if (!element.contains(hit)) throw new Error("元素被遮挡")
    if (args.button === "right" || args.button === "middle") {
      const right = args.button === "right"
      element.dispatchEvent(
        new MouseEvent(right ? "contextmenu" : "auxclick", {
          bubbles: true,
          button: right ? 2 : 1
        })
      )
    } else {
      element.click()
      if (args.clickCount === 2 && element.isConnected) {
        element.click()
        element.dispatchEvent(
          new MouseEvent("dblclick", { bubbles: true, detail: 2 })
        )
      }
    }
  } else if (method === "fill_element") {
    if (element.isContentEditable)
      element.textContent = `${args.clear === false ? element.textContent : ""}${args.text}`
    else {
      const prototype =
        element instanceof HTMLTextAreaElement
          ? HTMLTextAreaElement.prototype
          : HTMLInputElement.prototype
      const value = `${args.clear === false ? element.value : ""}${args.text}`
      Object.getOwnPropertyDescriptor(prototype, "value").set.call(
        element,
        value
      )
    }
    element.dispatchEvent(new Event("input", { bubbles: true }))
    element.dispatchEvent(new Event("change", { bubbles: true }))
  } else if (method === "select_option") {
    const options = [...element.options]
    if (
      (!element.multiple && args.values.length !== 1) ||
      args.values.some(
        (value) =>
          !options.some(
            (option) =>
              option.value === value &&
              !option.disabled &&
              !option.closest("optgroup[disabled]")
          )
      )
    )
      throw new Error("指定选项不可用")
    for (const option of options)
      option.selected = args.values.includes(option.value)
    element.dispatchEvent(new Event("input", { bubbles: true }))
    element.dispatchEvent(new Event("change", { bubbles: true }))
  } else if (method === "press_key") {
    element.focus()
    const key =
      {
        Up: "ArrowUp",
        Down: "ArrowDown",
        Left: "ArrowLeft",
        Right: "ArrowRight"
      }[args.key] || args.key
    const modifiers = args.modifiers || []
    for (const type of ["keydown", "keyup"])
      element.dispatchEvent(
        new KeyboardEvent(type, {
          key,
          bubbles: true,
          cancelable: true,
          ctrlKey: modifiers.includes("control"),
          altKey: modifiers.includes("alt"),
          shiftKey: modifiers.includes("shift"),
          metaKey: modifiers.includes("meta")
        })
      )
  } else if (method === "drag_element") {
    const dataTransfer = new DataTransfer()
    const dispatch = (target, type) =>
      target.dispatchEvent(
        new DragEvent(type, { dataTransfer, bubbles: true, cancelable: true })
      )
    if (!dispatch(element, "dragstart")) throw new Error("网页取消了拖拽")
    dispatch(destination, "dragenter")
    dispatch(destination, "dragover")
    dispatch(destination, "drop")
    dispatch(element, "dragend")
  } else throw new Error("未知页面操作")
  return { ...source, actionDispatched: true }
}
