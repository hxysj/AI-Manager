// 通过 Chromium 输入路由派发事件，让依赖真实输入的网页表单收到默认行为。
export async function pageInput(
  session,
  invoke,
  method,
  args,
  signal,
  requireDocument,
  beforeDispatch = async () => {}
) {
  let started = false
  const send = async (command, params, mutates = true, onDispatch) => {
    signal.throwIfAborted()
    await requireDocument()
    if (mutates && !started) {
      await beforeDispatch()
      signal.throwIfAborted()
      started = true
    }
    onDispatch?.()
    return session.send(command, params)
  }
  const point = async (target, scroll = true) => {
    if (scroll) await invoke("input_target", { target, scroll: true })
    return invoke("input_target", { target, scroll: false })
  }
  const mouse = async ({
    from,
    to,
    button = "left",
    count = 1,
    hover = false
  }) => {
    const command = "Input.dispatchMouseEvent"
    let pending
    const buttons = { left: 1, right: 2, middle: 4 }[button]
    await send(command, { ...from, type: "mouseMoved" }, hover)
    if (hover) return
    try {
      for (let clickCount = 1; clickCount <= count; clickCount++) {
        const event = { ...from, button, buttons, clickCount }
        await send(command, { ...event, type: "mousePressed" }, true, () => {
          pending = { ...event, type: "mouseReleased", buttons: 0 }
        })
        if (to) {
          for (let step = 1; step <= 12; step++) {
            const end = {
              x: Math.round(from.x + ((to.x - from.x) * step) / 12),
              y: Math.round(from.y + ((to.y - from.y) * step) / 12)
            }
            await send(command, {
              ...end,
              type: "mouseMoved",
              button,
              buttons
            })
            Object.assign(pending, end)
          }
        }
        await send(command, pending)
        pending = null
      }
    } finally {
      // 已发送按下的事件在错误或取消时也要释放。
      if (pending) await session.send(command, pending).catch(() => {})
    }
  }
  const keyPress = async (input, modifiers = []) => {
    const command = "Input.dispatchKeyEvent"
    const aliases = {
      Up: "ArrowUp",
      Down: "ArrowDown",
      Left: "ArrowLeft",
      Right: "ArrowRight",
      Esc: "Escape",
      Ctrl: "Control",
      Space: " "
    }
    const key = aliases[input] || input
    const codes = {
      Backspace: 8,
      Tab: 9,
      Enter: 13,
      Shift: 16,
      Control: 17,
      Alt: 18,
      Escape: 27,
      " ": 32,
      PageUp: 33,
      PageDown: 34,
      End: 35,
      Home: 36,
      ArrowLeft: 37,
      ArrowUp: 38,
      ArrowRight: 39,
      ArrowDown: 40,
      Delete: 46,
      Meta: 91
    }
    const bits = { alt: 1, control: 2, meta: 4, shift: 8 }
    const event = {
      key,
      windowsVirtualKeyCode:
        codes[key] ||
        (/^[\x20-\x7e]$/.test(key) ? key.toUpperCase().charCodeAt(0) : 0),
      modifiers: modifiers.reduce((mask, name) => mask | bits[name], 0)
    }
    const text = modifiers.some((name) => name !== "shift")
      ? undefined
      : key === "Enter"
        ? "\r"
        : key.length === 1
          ? key
          : undefined
    let pressed = false
    try {
      await send(command, { ...event, type: "keyDown", text }, true, () => {
        pressed = true
      })
    } finally {
      if (pressed)
        await session.send(command, { ...event, type: "keyUp" }).catch(() => {})
    }
  }
  if (method === "drag_element") {
    const from = await point(args.from)
    const to = await point(args.to, false)
    await mouse({ from, to })
  } else if (method === "press_key") {
    if (args.target) await mouse({ from: await point(args.target) })
    await keyPress(args.key, args.modifiers)
  } else {
    await mouse({
      from: await point(args.target),
      hover: method === "hover_element",
      button: args.button,
      count: args.clickCount
    })
    if (method === "fill_element") {
      await invoke("editable_target", { target: args.target })
      if (args.clear) {
        const { os } = await chrome.runtime.getPlatformInfo()
        await keyPress("A", [os === "mac" ? "meta" : "control"])
        await keyPress("Backspace")
      } else {
        await keyPress("End", ["control"])
      }
      if (args.text) await send("Input.insertText", { text: args.text })
    }
  }
  return { actionDispatched: true }
}
