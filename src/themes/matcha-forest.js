import { markRaw } from "vue"
import ThemeSprite from "@/components/ThemeSprite.vue"
import ThemeScene from "@/components/ThemeScene.vue"
import ThemePageChip from "@/components/ThemePageChip.vue"
import ThemeToolsCard from "@/components/ThemeToolsCard.vue"

const Sprite = markRaw(ThemeSprite)
const Scene = markRaw(ThemeScene)
const PageChip = markRaw(ThemePageChip)
const ToolsCard = markRaw(ThemeToolsCard)

const forestItems = [
  { id: "sprout", label: "小树苗", motto: "深呼吸，让眼睛在绿意里歇一会" },
  { id: "clover", label: "四叶草", motto: "今天也会遇到顺手的小幸运" },
  { id: "mushroom", label: "小蘑菇", motto: "雨后林间安静又松软" },
  { id: "pinecone", label: "松果", motto: "把细碎的灵感一颗颗收藏起来" },
  { id: "hedgehog", label: "小刺猬", motto: "背着树叶慢慢走，稳步向前" },
  { id: "dewdrop", label: "晨露", motto: "清爽柔和，久看屏幕也不刺眼" }
]

const viewSpriteMap = {
  calendar: "dewdrop",
  providers: "pinecone",
  usage: "sprout",
  skills: "clover",
  sessions: "hedgehog",
  rules: "mushroom",
  tools: "sprout",
  settings: "clover",
  logs: "dewdrop"
}

const noteMap = {
  providers: "松果稳稳收拢你的模型通道",
  usage: "绿意盎然，细看每一笔增长",
  skills: "四叶草为你收集好用技能",
  sessions: "小刺猬陪你整理过往对话",
  rules: "林间小蘑菇安静守护规则",
  settings: "调出最柔和舒适的工作环境",
  logs: "晨露清澈，运行记录一目了然"
}

const toastIcons = {
  info: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><path d="M16 6c4.8 6 7.5 9.5 7.5 13.5a7.5 7.5 0 0 1-15 0C8.5 15.5 11.2 12 16 6Z" fill="#a4d1b1" stroke="#498662" stroke-width="1.5"/><circle cx="13.8" cy="18.5" r="1.5" fill="#fafdfa"/></svg>`,
  success: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><path d="M16 25V14" stroke="#498662" stroke-width="2" stroke-linecap="round"/><path d="M16 16c-.8-5.5-6-7.5-8.5-5.5-1.2 3.5 2 7.5 8.5 6.8M16 14.5c.8-5.5 6-7.5 8.5-5.5 1.2 3.5-2 7.5-8.5 6.8" fill="#7da868" stroke="#2d3b33" stroke-width="1.4"/></svg>`,
  warning: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><ellipse cx="16" cy="17.5" rx="6.8" ry="8.5" fill="#a87b4c" stroke="#2d3b33" stroke-width="1.5"/><path d="M11 14l10 5M21 14l-10 5" stroke="#6e4d2d" stroke-width="1.3"/></svg>`,
  error: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><path d="M12 18h8v6a3 3 0 0 1-3 3h-2a3 3 0 0 1-3-3v-6Z" fill="#faf4e8" stroke="#2d3b33" stroke-width="1.4"/><path d="M7 18.5c0-6 4-10.5 9-10.5s9 4.5 9 10.5H7Z" fill="#bd5d5d" stroke="#2d3b33" stroke-width="1.4"/><circle cx="13" cy="14" r="1.4" fill="#fafdfa"/><circle cx="19" cy="13" r="1.6" fill="#fafdfa"/></svg>`
}

export const matchaForestTheme = {
  id: "matcha-forest",
  group: "featured",
  label: "森系抹茶",
  description: "低对比护眼的林间浅绿",
  baseMode: "light",
  swatches: ["#f1f6f1", "#a4d1b1", "#498662"],
  chartPalette: [
    "#498662",
    "#7da868",
    "#5b9ea0",
    "#c49b52",
    "#b5656c",
    "#6f6a96",
    "#8ec09f",
    "#8f7054"
  ],
  toast: toastIcons,
  slots: {
    "picker.trigger": {
      component: Sprite,
      props: { name: "sprout", size: 20 },
      replace: true
    },
    "picker.preview": {
      placement: "preview",
      items: [
        "sprout",
        "clover",
        "mushroom",
        "pinecone",
        "hedgehog",
        "dewdrop"
      ].map((name) => ({ component: Sprite, props: { name, size: 17 } }))
    },
    "sidebar.nav": ({ viewId } = {}) => ({
      component: Sprite,
      props: { name: viewSpriteMap[viewId] || "sprout", size: 20 }
    }),
    "tools.grid-tail": {
      component: ToolsCard,
      props: { title: "森系小栈", items: forestItems },
      placement: "grid-card"
    },
    "calendar.agenda-icon": {
      component: Sprite,
      props: { name: "dewdrop", size: 46 },
      replace: true
    },
    "page.accent": ({ viewId, align } = {}) => ({
      component: PageChip,
      props: {
        items: forestItems,
        initialId: viewSpriteMap[viewId] || "sprout",
        note: noteMap[viewId] || ""
      },
      placement: align === "end" ? "inline-end" : ""
    }),
    "empty.*": {
      component: Scene,
      props: {
        theme: "matcha-forest",
        mode: "empty",
        caption: "林间草地静悄悄，还没有新的记录"
      },
      placement: "empty"
    },
    "modal.announcement-decor": {
      component: Scene,
      props: { theme: "matcha-forest", mode: "announcement" },
      placement: "modal-decor",
      replace: true
    },
    "loading.global": {
      component: Sprite,
      props: { name: "sprout", size: 26 },
      replace: true,
      animation: "bob"
    },
    "loading.usage": {
      component: Sprite,
      props: { name: "clover", size: 26 },
      replace: true,
      animation: "bob"
    }
  }
}
