import { markRaw } from "vue"
import ThemeSprite from "@/components/ThemeSprite.vue"
import ThemeScene from "@/components/ThemeScene.vue"
import ThemePageChip from "@/components/ThemePageChip.vue"
import ThemeToolsCard from "@/components/ThemeToolsCard.vue"

const Sprite = markRaw(ThemeSprite)
const Scene = markRaw(ThemeScene)
const PageChip = markRaw(ThemePageChip)
const ToolsCard = markRaw(ThemeToolsCard)

const cats = [
  { id: "black-cat", label: "黑猫", motto: "夜深了，亮一盏暖灯陪你写代码" },
  { id: "orange-cat", label: "橘猫", motto: "今晚的猫粮和灵感都很充足" },
  { id: "ragdoll", label: "布偶", motto: "星光落在键盘上，慢慢来不着急" },
  { id: "calico", label: "三花", motto: "踩着月光替你巡逻每个页面" },
  { id: "crescent", label: "弯月", motto: "安静的夜晚最适合沉浸思考" },
  { id: "latte", label: "热奶咖", motto: "端一杯热拿铁，继续下一段旅程" }
]

const viewSpriteMap = {
  calendar: "crescent",
  providers: "black-cat",
  usage: "latte",
  skills: "ragdoll",
  sessions: "orange-cat",
  rules: "calico",
  tools: "black-cat",
  settings: "crescent",
  logs: "orange-cat"
}

const noteMap = {
  providers: "黑猫在星夜里守着每条通道",
  usage: "抿一口奶咖，看看今晚用量",
  skills: "布偶替你整理好技能清单",
  sessions: "橘猫陪你翻看深夜对话",
  rules: "三花轻步巡查你的规则库",
  settings: "调一调夜灯，让界面更趁手",
  logs: "橘猫盯着日志，一切安稳"
}

const toastIcons = {
  info: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><path d="M19 6.5a9.5 9.5 0 1 0 6 17.2 7.8 7.8 0 1 1-6-17.2Z" fill="#f2c572"/><circle cx="23" cy="10" r="1.8" fill="#a892e6"/></svg>`,
  success: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><path d="M9 14 7.5 6.5l6 3.5M23 14l1.5-7.5-6 3.5" fill="#2c334d" stroke="#f2c572" stroke-width="1.5" stroke-linejoin="round"/><path d="M7 20c0-6.8 3.8-11 9-11s9 4.2 9 11c0 5-3.5 7.5-9 7.5S7 25 7 20Z" fill="#2c334d" stroke="#f2c572" stroke-width="1.5"/><path d="M11.5 17.5q1.2-1.4 2.4 0M18.1 17.5q1.2-1.4 2.4 0" stroke="#79d4a6" stroke-width="1.5" stroke-linecap="round"/><path d="M14 20.5q2 1.6 4 0" stroke="#f2c572" stroke-width="1.4" stroke-linecap="round"/></svg>`,
  warning: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><path d="M7 20c0-6.8 3.8-11 9-11s9 4.2 9 11c0 5-3.5 7.5-9 7.5S7 25 7 20Z" fill="#e8ab68" stroke="#45332a" stroke-width="1.5"/><circle cx="12.8" cy="17.5" r="1.4" fill="#282124"/><circle cx="19.2" cy="17.5" r="1.4" fill="#282124"/><path d="M14.5 21h3" stroke="#45332a" stroke-width="1.5" stroke-linecap="round"/></svg>`,
  error: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><path d="M7 20c0-6.8 3.8-11 9-11s9 4.2 9 11c0 5-3.5 7.5-9 7.5S7 25 7 20Z" fill="#2c334d" stroke="#f58a99" stroke-width="1.5"/><path d="M11.5 16.5l2.5 2.5M14 16.5l-2.5 2.5M18 16.5l2.5 2.5M20.5 16.5l-2.5 2.5" stroke="#f58a99" stroke-width="1.5" stroke-linecap="round"/></svg>`
}

export const starryNekoTheme = {
  id: "starry-neko",
  group: "featured",
  label: "星夜猫咖",
  description: "暖灯星空的暗色治愈系",
  baseMode: "dark",
  swatches: ["#131724", "#a892e6", "#f2c572"],
  chartPalette: [
    "#f2c572",
    "#a892e6",
    "#6fa9e8",
    "#79d4a6",
    "#f095ad",
    "#e8a468",
    "#82c7d9",
    "#c9a4f5"
  ],
  toast: toastIcons,
  slots: {
    "picker.trigger": {
      component: Sprite,
      props: { name: "black-cat", size: 20 },
      replace: true
    },
    "picker.preview": {
      placement: "preview",
      items: [
        "black-cat",
        "orange-cat",
        "ragdoll",
        "calico",
        "crescent",
        "latte"
      ].map((name) => ({ component: Sprite, props: { name, size: 17 } }))
    },
    "sidebar.nav": ({ viewId } = {}) => ({
      component: Sprite,
      props: { name: viewSpriteMap[viewId] || "black-cat", size: 20 }
    }),
    "tools.grid-tail": {
      component: ToolsCard,
      props: { title: "深夜猫咖", items: cats },
      placement: "grid-card"
    },
    "calendar.agenda-icon": {
      component: Sprite,
      props: { name: "crescent", size: 46 },
      replace: true
    },
    "page.accent": ({ viewId, align } = {}) => ({
      component: PageChip,
      props: {
        items: cats,
        initialId: viewSpriteMap[viewId] || "black-cat",
        note: noteMap[viewId] || ""
      },
      placement: align === "end" ? "inline-end" : ""
    }),
    "empty.*": {
      component: Scene,
      props: {
        theme: "starry-neko",
        mode: "empty",
        caption: "窗台外星光闪烁，这里暂时还空着"
      },
      placement: "empty"
    },
    "modal.announcement-decor": {
      component: Scene,
      props: { theme: "starry-neko", mode: "announcement" },
      placement: "modal-decor",
      replace: true
    },
    "loading.global": {
      component: Sprite,
      props: { name: "black-cat", size: 26 },
      replace: true,
      animation: "bob"
    },
    "loading.usage": {
      component: Sprite,
      props: { name: "latte", size: 26 },
      replace: true,
      animation: "bob"
    }
  }
}
