import { markRaw } from "vue"
import ThemeSprite from "@/components/ThemeSprite.vue"
import ThemeScene from "@/components/ThemeScene.vue"
import ThemePageChip from "@/components/ThemePageChip.vue"
import ThemeToolsCard from "@/components/ThemeToolsCard.vue"

const Sprite = markRaw(ThemeSprite)
const Scene = markRaw(ThemeScene)
const PageChip = markRaw(ThemePageChip)
const ToolsCard = markRaw(ThemeToolsCard)

const inkItems = [
  { id: "seal", label: "朱砂印", motto: "落印生辉，事事有回响" },
  { id: "bamboo", label: "翠竹", motto: "虚心有节，代码亦如清风" },
  { id: "mountain", label: "远山", motto: "淡墨留白，心静自然清" },
  { id: "fan", label: "折扇", motto: "轻摇折扇，从容应对繁务" },
  { id: "cloud", label: "祥云", motto: "云卷云舒，流水行云" },
  { id: "pine", label: "青松", motto: "松烟入墨，稳健长青" }
]

const viewSpriteMap = {
  calendar: "seal",
  providers: "mountain",
  usage: "fan",
  skills: "bamboo",
  sessions: "cloud",
  rules: "seal",
  tools: "pine",
  settings: "mountain",
  logs: "bamboo"
}

const noteMap = {
  providers: "远山含黛，诸路模型皆通",
  usage: "清风徐来，细览笔墨耗用",
  skills: "竹影摇曳，各艺井然有序",
  sessions: "云水往来，留存旧日谈录",
  rules: "朱印为凭，章法清晰分明",
  settings: "案头规整，动静皆宜",
  logs: "松风翠竹，静录运行始末"
}

const toastIcons = {
  info: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><rect x="6" y="6" width="20" height="20" rx="3" fill="#3d6e70"/><rect x="8.5" y="8.5" width="15" height="15" rx="1.5" stroke="#fcfaf5" stroke-width="1.4"/><path d="M16 11v10M12 15h8" stroke="#fcfaf5" stroke-width="1.4" stroke-linecap="round"/></svg>`,
  success: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><rect x="6" y="6" width="20" height="20" rx="3" fill="#3e7a58"/><path d="M11 16.5l3.5 3.5 6.5-7" stroke="#fcfaf5" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>`,
  warning: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><rect x="6" y="6" width="20" height="20" rx="3" fill="#9e6b24"/><path d="M16 11v6M16 20.5v.5" stroke="#fcfaf5" stroke-width="2" stroke-linecap="round"/></svg>`,
  error: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><rect x="6" y="6" width="20" height="20" rx="3" fill="#b84a3e"/><path d="M12 12l8 8M20 12l-8 8" stroke="#fcfaf5" stroke-width="2" stroke-linecap="round"/></svg>`
}

export const inkWashTheme = {
  id: "ink-wash",
  group: "featured",
  label: "松烟水墨",
  description: "宣纸黛青的东方雅致系",
  baseMode: "light",
  swatches: ["#f6f3eb", "#3d6e70", "#b84a3e"],
  chartPalette: [
    "#3d6e70",
    "#628c7d",
    "#b38a58",
    "#b84a3e",
    "#5c6d82",
    "#7e6980",
    "#8bb0b0",
    "#9c7c5c"
  ],
  toast: toastIcons,
  slots: {
    "picker.trigger": {
      component: Sprite,
      props: { name: "seal", size: 19 },
      replace: true
    },
    "picker.preview": {
      placement: "preview",
      items: ["seal", "bamboo", "mountain", "fan", "cloud", "pine"].map(
        (name) => ({ component: Sprite, props: { name, size: 17 } })
      )
    },
    "sidebar.nav": ({ viewId } = {}) => ({
      component: Sprite,
      props: { name: viewSpriteMap[viewId] || "seal", size: 20 }
    }),
    "tools.grid-tail": {
      component: ToolsCard,
      props: { title: "案头清供", items: inkItems, variant: "ink" },
      placement: "grid-card"
    },
    "calendar.agenda-icon": {
      component: Sprite,
      props: { name: "seal", size: 46 },
      replace: true
    },
    "page.accent": ({ viewId, align } = {}) => ({
      component: PageChip,
      props: {
        items: inkItems,
        initialId: viewSpriteMap[viewId] || "seal",
        note: noteMap[viewId] || "",
        variant: "ink"
      },
      placement: align === "end" ? "inline-end" : ""
    }),
    "empty.*": {
      component: Scene,
      props: {
        theme: "ink-wash",
        mode: "empty",
        caption: "山色空蒙，此处暂留一方素白"
      },
      placement: "empty"
    },
    "modal.announcement-decor": {
      component: Scene,
      props: { theme: "ink-wash", mode: "announcement" },
      placement: "modal-decor",
      replace: true
    },
    "loading.global": {
      component: Sprite,
      props: { name: "cloud", size: 26 },
      replace: true,
      animation: "bob"
    },
    "loading.usage": {
      component: Sprite,
      props: { name: "fan", size: 26 },
      replace: true,
      animation: "bob"
    }
  }
}
