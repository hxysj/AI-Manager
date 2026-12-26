import { markRaw } from "vue"
import ThemeSprite from "@/components/ThemeSprite.vue"
import ThemeScene from "@/components/ThemeScene.vue"
import ThemePageChip from "@/components/ThemePageChip.vue"
import ThemeToolsCard from "@/components/ThemeToolsCard.vue"

const Sprite = markRaw(ThemeSprite)
const Scene = markRaw(ThemeScene)
const PageChip = markRaw(ThemePageChip)
const ToolsCard = markRaw(ThemeToolsCard)

const pixelItems = [
  { id: "slime", label: "史莱姆", motto: "HP +10，今天也要元气打怪" },
  { id: "chest", label: "补给箱", motto: "打开宝箱，获得满格专注力" },
  { id: "sword", label: "勇者剑", motto: "一刀斩断所有 Bug 与报错" },
  { id: "potion", label: "能量瓶", motto: "MP 恢复完毕，继续推进主线" },
  { id: "heart", label: "红心", motto: "生命值全满，状态极佳" },
  { id: "ghost", label: "小幽灵", motto: "悄悄漂浮在历史存档旁边" },
  { id: "coin", label: "金币", motto: "今日经验与金币稳步入账" }
]

const viewSpriteMap = {
  calendar: "hourglass",
  providers: "chest",
  usage: "coin",
  skills: "sword",
  sessions: "ghost",
  rules: "potion",
  tools: "slime",
  settings: "heart",
  logs: "slime"
}

const noteMap = {
  providers: "补给箱已就绪，通道畅通",
  usage: "金币与 Token 战绩一览",
  skills: "装备好技能树，出发冒险",
  sessions: "小幽灵守护你的冒险存档",
  rules: "调配好 Buff 规则再开战",
  settings: "调整你的冒险者装备面板",
  logs: "史莱姆正在记录战斗日志"
}

const toastIcons = {
  info: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><rect x="10" y="6" width="12" height="3" fill="#ffd166"/><rect x="7" y="9" width="18" height="14" fill="#ffd166"/><rect x="10" y="23" width="12" height="3" fill="#e0a938"/><rect x="14" y="11" width="4" height="10" fill="#fff0b8"/></svg>`,
  success: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><rect x="8" y="8" width="6" height="3" fill="#ff6b8b"/><rect x="18" y="8" width="6" height="3" fill="#ff6b8b"/><rect x="5" y="11" width="22" height="7" fill="#ff6b8b"/><rect x="8" y="18" width="16" height="3" fill="#ff6b8b"/><rect x="11" y="21" width="10" height="3" fill="#e04c6e"/><rect x="14" y="24" width="4" height="3" fill="#e04c6e"/></svg>`,
  warning: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><rect x="14" y="6" width="4" height="12" fill="#ffd166"/><rect x="14" y="21" width="4" height="4" fill="#ffd166"/></svg>`,
  error: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><rect x="9" y="7" width="14" height="13" fill="#ff6b8b"/><rect x="11" y="20" width="10" height="5" fill="#ff6b8b"/><rect x="11" y="12" width="3" height="3" fill="#141526"/><rect x="18" y="12" width="3" height="3" fill="#141526"/><rect x="14" y="21" width="4" height="2" fill="#141526"/></svg>`
}

export const pixelQuestTheme = {
  id: "pixel-quest",
  group: "featured",
  label: "8-Bit 像素冒险",
  description: "复古街机暗色像素风",
  baseMode: "dark",
  swatches: ["#141526", "#ffd166", "#3be0c2"],
  chartPalette: [
    "#3be0c2",
    "#ffd166",
    "#ff6b8b",
    "#7b8cff",
    "#5ce69b",
    "#c88cff",
    "#ff9f5a",
    "#66b8ff"
  ],
  toast: toastIcons,
  slots: {
    "picker.trigger": {
      component: Sprite,
      props: { name: "slime", size: 20 },
      replace: true
    },
    "picker.preview": {
      placement: "preview",
      items: ["slime", "heart", "chest", "potion", "sword", "coin"].map(
        (name) => ({ component: Sprite, props: { name, size: 17 } })
      )
    },
    "sidebar.nav": ({ viewId } = {}) => ({
      component: Sprite,
      props: { name: viewSpriteMap[viewId] || "slime", size: 20 }
    }),
    "tools.grid-tail": {
      component: ToolsCard,
      props: { title: "每日补给箱", items: pixelItems, variant: "pixel" },
      placement: "grid-card"
    },
    "calendar.agenda-icon": {
      component: Sprite,
      props: { name: "hourglass", size: 46 },
      replace: true
    },
    "page.accent": ({ viewId, align } = {}) => ({
      component: PageChip,
      props: {
        items: pixelItems,
        initialId: viewSpriteMap[viewId] || "slime",
        note: noteMap[viewId] || "",
        variant: "pixel"
      },
      placement: align === "end" ? "inline-end" : ""
    }),
    "empty.*": {
      component: Scene,
      props: {
        theme: "pixel-quest",
        mode: "empty",
        caption: "宝箱空空如也，去开启新的冒险吧"
      },
      placement: "empty"
    },
    "modal.announcement-decor": {
      component: Scene,
      props: { theme: "pixel-quest", mode: "announcement" },
      placement: "modal-decor",
      replace: true
    },
    "loading.global": {
      component: Sprite,
      props: { name: "slime", size: 26 },
      replace: true,
      animation: "bob"
    },
    "loading.usage": {
      component: Sprite,
      props: { name: "coin", size: 26 },
      replace: true,
      animation: "bob"
    }
  }
}
