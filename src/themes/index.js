import { reactive, ref } from "vue"
import { sumikkoTheme } from "@/themes/sumikko"
import { starryNekoTheme } from "@/themes/starry-neko"
import { pixelQuestTheme } from "@/themes/pixel-quest"
import { inkWashTheme } from "@/themes/ink-wash"
import { matchaForestTheme } from "@/themes/matcha-forest"

export const THEME_STORAGE_KEY = "ai-manager-theme"
export const DEFAULT_THEME = "light"

// 响应式主题注册表：后续新增主题只需编写主题包并调用 registerTheme，无需修改业务页面。
const themeList = reactive([])
const themeMap = new Map()

export function registerTheme(themePack) {
  if (!themePack?.id) return
  const normalizedPack = {
    group: "featured",
    baseMode: "light",
    swatches: [],
    slots: {},
    ...themePack
  }
  const existingIndex = themeList.findIndex(
    (item) => item.id === normalizedPack.id
  )
  if (existingIndex >= 0) {
    themeList.splice(existingIndex, 1, normalizedPack)
  } else {
    themeList.push(normalizedPack)
  }
  themeMap.set(normalizedPack.id, normalizedPack)
}

registerTheme({
  id: "light",
  group: "basic",
  label: "晴朗白天",
  description: "清爽通透的日间配色",
  baseMode: "light",
  swatches: ["#ffffff", "#eff6ff", "#2563eb"],
  slots: {}
})

registerTheme({
  id: "dark",
  group: "basic",
  label: "静谧暗夜",
  description: "低光护眼的深色配色",
  baseMode: "dark",
  swatches: ["#101214", "#1d2d44", "#60a5fa"],
  slots: {}
})

registerTheme(sumikkoTheme)
registerTheme(starryNekoTheme)
registerTheme(pixelQuestTheme)
registerTheme(inkWashTheme)
registerTheme(matchaForestTheme)

export const THEME_OPTIONS = themeList

export function isValidTheme(value) {
  return typeof value === "string" && themeMap.has(value)
}

export function normalizeTheme(value) {
  return isValidTheme(value) ? value : DEFAULT_THEME
}

export function getThemeOption(themeId) {
  return themeMap.get(normalizeTheme(themeId)) || themeList[0]
}

// Tauri 原生窗口与 Monaco 等底层能力仅支持 light/dark，统一映射基础明暗模式。
export function getThemeBaseMode(themeId) {
  return getThemeOption(themeId).baseMode
}

export function readSavedTheme() {
  try {
    return normalizeTheme(window.localStorage.getItem(THEME_STORAGE_KEY))
  } catch {
    return DEFAULT_THEME
  }
}

export const activeThemeId = ref(readSavedTheme())

export function syncThemeState(themeId) {
  const normalized = normalizeTheme(themeId)
  activeThemeId.value = normalized
  return normalized
}

// 按槽位名称解析当前主题的装饰描述符；支持精确匹配、前缀通配（如 "button.*"）与函数解析。
export function resolveThemeSlot(
  slotName,
  context = {},
  themeId = activeThemeId.value
) {
  const pack = getThemeOption(themeId)
  const slots = pack?.slots
  if (!slots || !slotName) return null

  let entry = slots[slotName]
  if (!entry) {
    const dotIndex = slotName.indexOf(".")
    if (dotIndex > 0) {
      entry = slots[`${slotName.slice(0, dotIndex)}.*`]
    }
  }
  if (!entry) return null

  return typeof entry === "function" ? entry(context, slotName) : entry
}

// 读取当前主题为 Toast 消息配置的情绪贴纸 SVG，未配置时返回空字符串。
export function getThemeToastIcon(
  type = "info",
  themeId = activeThemeId.value
) {
  const pack = getThemeOption(themeId)
  return pack?.toast?.[type] || pack?.toast?.info || ""
}

const defaultChartPalette = [
  "#3b82f6",
  "#14a38e",
  "#bd842e",
  "#7b6ea8",
  "#b05c5c",
  "#5d7fa4",
  "#8aa7c4",
  "#c2a64c"
]

// 读取当前主题的数据可视化色板，未配置时回退默认商务色板。
export function getThemeChartPalette(themeId = activeThemeId.value) {
  const pack = getThemeOption(themeId)
  return Array.isArray(pack?.chartPalette) && pack.chartPalette.length
    ? pack.chartPalette
    : defaultChartPalette
}
