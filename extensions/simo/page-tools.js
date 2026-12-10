// 在已授权文档的隔离世界中复用点选器保存的元素引用。
export function pageTool(method, args) {
  // 注入结果里携带页面异常，调用方可区分读取失败与合法空内容。
  try {
    return { ok: true, value: execute() }
  } catch (error) {
    return { ok: false, error: error.message || String(error) }
  }
  function execute() {
    const state = globalThis.__webGuidePage
    if (!state) throw new Error("页面授权已失效")
    const privateNodes =
      'input[type=password],input[type=hidden],[autocomplete*="password"],[autocomplete="one-time-code"],[data-private],[data-simo-control]'
    const visible = (element) =>
      element?.nodeType === Node.ELEMENT_NODE &&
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
    const resolve = (target, allowMissing = false) => {
      if (!target) return null
      let element
      if (target.ref) element = state.elements.get(target.ref)
      else if (target.selector) {
        const matches = document.querySelectorAll(target.selector)
        if (matches.length > 1 && allowMissing)
          throw new Error("条件选择器必须唯一")
        if (matches.length === 1) element = matches[0]
      } else if (target.xpath) {
        const matches = document.evaluate(
          target.xpath,
          document,
          null,
          XPathResult.ORDERED_NODE_SNAPSHOT_TYPE
        )
        if (matches.snapshotLength > 1 && allowMissing)
          throw new Error("条件 XPath 必须唯一")
        if (matches.snapshotLength === 1) element = matches.snapshotItem(0)
      } else if (Number.isFinite(target.x) && Number.isFinite(target.y))
        element = document.elementFromPoint(target.x, target.y)
      if (allowMissing && !element?.isConnected) return null
      if (allowMissing && !element.closest(privateNodes)) return element
      if (!visible(element)) throw new Error("页面元素已失效、不唯一或不可见")
      return element
    }
    const remember = (element) => {
      state.refs ??= new WeakMap()
      const current = state.refs.get(element)
      if (state.elements.has(current)) return current
      const ref = crypto.randomUUID()
      if (state.elements.size >= 300)
        state.elements.delete(state.elements.keys().next().value)
      state.elements.set(ref, element)
      state.refs.set(element, ref)
      return ref
    }
    const rectOf = (element) => {
      let { x, y, width, height } = element.getBoundingClientRect()
      let owner = element.ownerDocument
      while (owner !== document && owner.defaultView?.frameElement) {
        const frame = owner.defaultView.frameElement
        const rect = frame.getBoundingClientRect()
        x += rect.x + frame.clientLeft
        y += rect.y + frame.clientTop
        owner = frame.ownerDocument
      }
      return { x, y, width, height }
    }
    if (method === "document_check") return true
    if (method === "download_link") {
      const element = resolve(args.target).closest("a[href]")
      if (!element) throw new Error("下载目标需要是直接文件链接")
      const url = new URL(element.href)
      if (
        !["http:", "https:"].includes(url.protocol) ||
        url.username ||
        url.password
      )
        throw new Error("此链接不能作为文件下载地址")
      return {
        ref: remember(element),
        label: label(element) || "文件链接",
        url: url.href,
        safeUrl: `${url.origin}${url.pathname}`
      }
    }
    if (method === "file_input") {
      const matches = document.querySelectorAll(args.selector)
      if (matches.length !== 1)
        throw new Error("上传控件必须由唯一的 CSS 选择器定位")
      const element = matches[0]
      if (
        !element.matches('input[type="file"]:not(:disabled)') ||
        element.closest(privateNodes)
      )
        throw new Error("所选元素不是可用的文件输入框")
      const ref = remember(element)
      if (args.ref && ref !== args.ref)
        throw new Error("确认后文件输入框已变化，请重新定位")
      return {
        ref,
        label: label(element) || "文件输入框",
        multiple: element.multiple,
        fileCount: element.files.length
      }
    }
    if (method === "check_expectations") {
      for (const [index, condition] of args.expect.entries()) {
        const { target, field, name, equals } = condition
        const element = resolve(target, field === "exists")
        let current
        if (field === "exists") current = Boolean(element)
        else if (field === "text") current = element.textContent
        else if (
          field === "value" &&
          element.matches("input, textarea, select")
        )
          current = element.value
        else if (
          field === "checked" &&
          element.matches("input[type=checkbox],input[type=radio]")
        )
          current = element.checked
        else if (
          field === "attribute" &&
          /^(id|class|role|title|aria-[\w-]+|data-[\w-]+)$/i.test(name) &&
          !/(token|secret|credential|password|cookie|key)/i.test(name)
        )
          current = element.getAttribute(name)
        else throw new Error(`网页操作条件 ${index + 1} 不支持此字段`)
        // 条件只用于核对，不把当前字段内容回传给模型。
        if (current !== equals)
          throw new Error(`网页操作条件 ${index + 1} 已变化，请重新观察页面`)
      }
      return true
    }
    if (method === "input_target") {
      const element = resolve(args.target)
      if (!element || element.matches(":disabled,[aria-disabled=true]"))
        throw new Error("元素不可操作")
      if (args.scroll)
        element.scrollIntoView({ block: "center", inline: "center" })
      const point = (node) => {
        const rect = node.getBoundingClientRect()
        const view = node.ownerDocument.defaultView
        const left = Math.max(0, rect.left)
        const top = Math.max(0, rect.top)
        const right = Math.min(view.innerWidth, rect.right)
        const bottom = Math.min(view.innerHeight, rect.bottom)
        if (left >= right || top >= bottom)
          throw new Error("元素未进入可见视口")
        return { x: (left + right) / 2, y: (top + bottom) / 2 }
      }
      let { x, y } = point(element)
      let node = element
      for (;;) {
        const hit = node.getRootNode().elementFromPoint(x, y)
        if (!node.contains(hit)) throw new Error("元素被遮挡")
        const frame = node.ownerDocument.defaultView?.frameElement
        if (!frame) break
        const rect = frame.getBoundingClientRect()
        x += rect.x + frame.clientLeft
        y += rect.y + frame.clientTop
        node = frame
      }
      return { x, y }
    }
    if (method === "editable_target") {
      const element = resolve(args.target)
      if (element.getRootNode().activeElement !== element)
        throw new Error("目标未获得输入焦点")
      return true
    }
    if (method === "press_key" && !args.target && !args.confirmed)
      return {
        label: "当前网页焦点",
        focusRef: document.activeElement
          ? remember(document.activeElement)
          : null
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
    const root = document.documentElement
    const excluded = `${privateNodes},input,textarea,select,[contenteditable],script,style,noscript,[hidden],[aria-hidden=true]`
    const attributes = (element) =>
      Object.fromEntries(
        [...element.attributes]
          .filter(({ name }) =>
            /^(id|class|role|name|type|title|placeholder|href|src|for|tabindex|aria-|data-testid|data-test|data-qa)/i.test(
              name
            )
          )
          .map(({ name, value }) => {
            if (["href", "src"].includes(name)) {
              try {
                const url = new URL(value, element.baseURI)
                value = ["http:", "https:"].includes(url.protocol)
                  ? `${url.origin}${url.pathname}`
                  : value.startsWith("#")
                    ? value
                    : ""
              } catch {
                value = ""
              }
            }
            return [name, value.slice(0, 240)]
          })
      )
    const readHTML = (element) => {
      const clone = element.cloneNode(true)
      for (const node of [clone, ...clone.querySelectorAll("*")]) {
        if (node.matches(`${privateNodes},script,style,template,noscript`)) {
          if (node === clone) throw new Error("该节点不允许读取 HTML")
          node.remove()
          continue
        }
        for (const { name, value } of [...node.attributes]) {
          if (
            /^(on|srcdoc$|nonce$|style$|value$)/i.test(name) ||
            /password|secret|credential|token|api[-_]?key|session/i.test(name)
          ) {
            node.removeAttribute(name)
          } else if (
            [
              "href",
              "src",
              "action",
              "formaction",
              "poster",
              "srcset",
              "ping"
            ].includes(name)
          ) {
            const safe = attributes(node)[name]
            if (safe && !value.startsWith("#")) node.setAttribute(name, safe)
            else if (!safe) node.removeAttribute(name)
          }
        }
        if (node.matches("textarea,[contenteditable]")) node.textContent = ""
      }
      return clone.outerHTML
    }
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
        const value = target.isContentEditable
          ? target.textContent
          : target.value
        matches =
          args.clear === false
            ? value?.endsWith(args.text)
            : value === args.text
      }
      if (
        target instanceof HTMLSelectElement &&
        args.action === "select_option"
      )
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
      const nodes = []
      const frames = []
      const collect = (scope) => {
        for (const element of scope.querySelectorAll("*")) {
          if (!visible(element)) continue
          if (
            element.matches(
              "a[href],button,input,textarea,select,summary,[role],[tabindex],[contenteditable=true]"
            )
          )
            nodes.push(element)
          if (element.shadowRoot) collect(element.shadowRoot)
          if (element.localName === "iframe") {
            const doc = element.contentDocument
            frames.push({
              url: attributes(element).src || "",
              rect: rectOf(element),
              accessible: Boolean(doc)
            })
            if (doc) collect(doc)
          }
        }
      }
      collect(document)
      const elements = nodes.slice(0, 160).map((element) => {
        const rect = rectOf(element)
        const elementRoot = element.getRootNode()
        const mainDocument = elementRoot === document
        return {
          ref: remember(element),
          tag: element.localName,
          name: label(element),
          role: element.getAttribute("role") || element.localName,
          selector: mainDocument
            ? element.id &&
              document.querySelectorAll(`#${CSS.escape(element.id)}`).length ===
                1
              ? `#${CSS.escape(element.id)}`
              : xpathOf(element)
                  .slice(1)
                  .split("/")
                  .map((part) => part.replace(/\[(\d+)\]$/, ":nth-of-type($1)"))
                  .join(" > ")
            : null,
          xpath: mainDocument ? xpathOf(element) : null,
          frameUrl:
            element.ownerDocument !== document
              ? `${element.ownerDocument.location.origin}${element.ownerDocument.location.pathname}`
              : undefined,
          rect,
          disabled: element.matches(":disabled,[aria-disabled=true]"),
          checked: element.matches(":checked"),
          attributes: attributes(element),
          ...(element.localName === "select"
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
      const html = readHTML(root)
      const body = visibleText(root)
      return {
        ...source,
        elements,
        elementsTruncated: nodes.length > elements.length,
        loading: document.readyState !== "complete",
        canGoBack: globalThis.navigation?.canGoBack ?? false,
        canGoForward: globalThis.navigation?.canGoForward ?? false,
        text: body.slice(0, 16000),
        truncated: body.length > 16000,
        html: html.slice(0, 32000),
        htmlLength: html.length,
        htmlTruncated: html.length > 32000,
        viewport: { width: innerWidth, height: innerHeight },
        scroll: {
          x: scrollX,
          y: scrollY,
          width: scroller.scrollWidth,
          height: scroller.scrollHeight
        },
        frames: frames.slice(0, 30)
      }
    }
    if (method === "read_page") {
      state.readCaptures ??= new Map()
      let captureId = args.captureId
      let capture = state.readCaptures.get(captureId)
      if (captureId) {
        if (
          !capture ||
          capture.location !== location.href ||
          (args.selector != null && args.selector !== capture.selector) ||
          (args.elementId != null && args.elementId !== capture.elementId)
        )
          throw new Error("页面快照已失效或范围不匹配，请从第一页重新读取")
      } else {
        let element = args.elementId ? resolve({ ref: args.elementId }) : root
        if (!args.elementId && args.selector) {
          const matches = document.querySelectorAll(args.selector)
          if (matches.length !== 1)
            throw new Error(
              `HTML 子树选择器匹配到 ${matches.length} 个节点，需要唯一匹配`
            )
          element = matches[0]
          if (element.closest(privateNodes))
            throw new Error("该节点不允许读取 HTML")
        }
        const html = readHTML(element)
        const limit = /[\uDC00-\uDFFF]/.test(html.charAt(512000))
          ? 511999
          : 512000
        const selection = getSelection()
        const anchor = selection?.anchorNode?.parentElement
        const focus = selection?.focusNode?.parentElement
        capture = {
          html: html.slice(0, limit),
          location: location.href,
          selector: args.selector,
          elementId: args.elementId,
          meta: {
            ...source,
            ...(element !== root ? describe(element) : {}),
            htmlLength: html.length,
            captureTruncated: html.length > limit,
            text: visibleText(element).slice(0, 8000),
            selection:
              element === root &&
              visible(anchor) &&
              visible(focus) &&
              !anchor.closest(excluded) &&
              !focus.closest(excluded)
                ? String(selection).slice(0, 1500)
                : ""
          }
        }
        captureId = crypto.randomUUID()
        // 只保存最近四份快照，后续分页在同一文档内使用固定的内容。
        if (state.readCaptures.size >= 4)
          state.readCaptures.delete(state.readCaptures.keys().next().value)
        state.readCaptures.set(captureId, capture)
      }
      const { html } = capture
      const offset = Math.max(0, args.offset || 0)
      let end = Math.min(html.length, offset + (args.maxLength || 32000))
      // 不在 UTF-16 代理对中间截断分页。
      if (/[\uDC00-\uDFFF]/.test(html.charAt(end))) end--
      return {
        ...capture.meta,
        captureId,
        html: html.slice(offset, end),
        offset,
        nextOffset: end < html.length ? end : null,
        truncated: end < html.length || capture.meta.captureTruncated
      }
    }
    if (method === "read_fields") {
      // 所有字段使用同一份文档，敏感控件与输入值不进入结果。
      const fields = args.fields.map(({ name, selector, field }) => {
        const nodes = [...document.querySelectorAll(selector)].filter(
          (node) =>
            visible(node) && !node.closest("[hidden],[aria-hidden=true]")
        )
        if (field === "exists")
          return { name, matches: nodes.length, value: nodes.length > 0 }
        const values = nodes.slice(0, 20).map((node) => {
          if (field === "href")
            return attributes(node).href?.slice(0, 200) || null
          if (field === "checked") {
            if (node.matches("input[type=checkbox],input[type=radio]"))
              return node.checked
            const checked = node.getAttribute("aria-checked")
            if (checked === "mixed") return "mixed"
            return checked === "true"
              ? true
              : checked === "false"
                ? false
                : null
          }
          return node.closest(excluded) ? null : visibleText(node).slice(0, 200)
        })
        return {
          name,
          matches: nodes.length,
          values,
          truncated: nodes.length > values.length
        }
      })
      return { ...source, fields }
    }
    if (method === "read_table") {
      const table = resolve({ selector: args.selector })
      if (table.localName !== "table") throw new Error("目标不是 HTML 表格")
      const rows = [...table.rows].filter(
        (row) => visible(row) && !row.closest(excluded)
      )
      const offset = args.offset ?? 0
      const limit = args.limit ?? 20
      const page = rows.slice(offset, offset + limit).map((row, index) => {
        const cells = [...row.cells].filter(
          (cell) => visible(cell) && !cell.closest(excluded)
        )
        return {
          index: offset + index,
          cellsTruncated: cells.length > 20,
          cells: cells.slice(0, 20).map((cell) => {
            const content = visibleText(cell)
            return {
              text: content.slice(0, 120),
              header: cell.localName === "th",
              rowSpan: cell.rowSpan,
              colSpan: cell.colSpan,
              truncated: content.length > 120
            }
          })
        }
      })
      return {
        ...source,
        rows: page,
        rowCount: rows.length,
        nextOffset:
          offset + page.length < rows.length ? offset + page.length : null
      }
    }
    if (method === "wait_for_page") {
      if (!args.state || args.state === "loaded")
        return document.readyState === "complete"
      if (!args.selector) throw new Error("等待元素时请提供 CSS 选择器")
      const matches = [...document.querySelectorAll(args.selector)].filter(
        (node) => !node.closest(privateNodes)
      )
      if (args.state === "detached") return matches.length === 0
      if (args.state === "enabled")
        return (
          matches.length === 1 &&
          visible(matches[0]) &&
          !matches[0].closest(":disabled,[aria-disabled=true],[inert]")
        )
      const found = matches.some(visible)
      return args.state === "visible" ? found : !found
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
    if (method === "select_option" && element.localName !== "select")
      throw new Error("此元素不是原生下拉框")
    if (method !== "hover_element" && !args.confirmed) {
      const link =
        method === "click_element" ? element.closest("a[href]") : null
      return {
        ...describe(element),
        ref: remember(element),
        ...(/^https?:/.test(link?.origin || "")
          ? { destinationOrigin: link.origin }
          : {}),
        ...(destination
          ? { to: label(destination), toRef: remember(destination) }
          : {})
      }
    }
    if (method === "select_option") {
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
      const EventType = element.ownerDocument.defaultView.Event
      element.dispatchEvent(new EventType("input", { bubbles: true }))
      element.dispatchEvent(new EventType("change", { bubbles: true }))
    } else throw new Error("未知页面操作")
    return { ...source, actionDispatched: true }
  }
}
