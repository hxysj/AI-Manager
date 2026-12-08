export function isVisible(element: Element): boolean {
  const style = window.getComputedStyle(element)
  return (
    element.isConnected &&
    element.getClientRects().length > 0 &&
    style.visibility === "visible" &&
    style.opacity !== "0" &&
    !element.closest('[hidden], [aria-hidden="true"], [inert]')
  )
}

export function isUsableControl(element: Element): boolean {
  return (
    element instanceof HTMLElement &&
    isVisible(element) &&
    !element.closest(
      '[disabled], [aria-disabled="true"], [data-disabled="true"], .ds-button--disabled'
    ) &&
    window.getComputedStyle(element).pointerEvents !== "none"
  )
}

export function controlLabel(element: Element): string {
  // 控件描述用于区分发送、停止与同一编辑区内的其他图标按钮。
  return [
    element.getAttribute("aria-label"),
    element.getAttribute("title"),
    element.textContent
  ]
    .filter(Boolean)
    .join(" ")
    .trim()
}
