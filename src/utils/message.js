import { getThemeToastIcon } from "@/themes"
const messageContainers = new Map()

function ensureContainer(position) {
  const existing = messageContainers.get(position)
  if (existing) {
    return existing
  }

  const container = document.createElement("div")
  container.className = "app-message"
  if (position === "top-right")
    container.classList.add("app-message--top-right")
  document.body.appendChild(container)
  messageContainers.set(position, container)

  return container
}

function showMessage(type, message, position = "top-center") {
  const container = ensureContainer(position)
  const item = document.createElement("div")

  item.className = `app-message__item app-message__item--${type}`
  if (type === "error") item.setAttribute("role", "alert")
  const iconSvg = getThemeToastIcon(type)
  if (iconSvg) {
    item.classList.add("app-message-with-icon")
    const iconWrap = document.createElement("span")
    iconWrap.className = "app-message-icon"
    iconWrap.innerHTML = iconSvg
    const textWrap = document.createElement("span")
    textWrap.className = "app-message-text"
    textWrap.textContent = message
    item.append(iconWrap, textWrap)
  } else {
    item.textContent = message
  }
  container.appendChild(item)

  window.setTimeout(() => {
    item.classList.add("app-message__item--leaving")
    window.setTimeout(() => item.remove(), 180)
  }, 3200)
}

export const createMessage = {
  info(message) {
    showMessage("info", message)
  },
  success(message) {
    showMessage("success", message)
  },
  error(message, { position } = {}) {
    showMessage("error", message, position)
  },
  warning(message) {
    showMessage("warning", message)
  }
}
