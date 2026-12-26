import { markRaw } from "vue"
import SumikkoCharacter from "@/components/SumikkoCharacter.vue"
import SumikkoScene from "@/components/SumikkoScene.vue"
import SumikkoToolsCard from "@/components/SumikkoToolsCard.vue"
import SumikkoPageChip from "@/components/SumikkoPageChip.vue"

const Character = markRaw(SumikkoCharacter)
const Scene = markRaw(SumikkoScene)
const ToolsCard = markRaw(SumikkoToolsCard)
const PageChip = markRaw(SumikkoPageChip)

const viewCharacterMap = {
  calendar: "shirokuma",
  providers: "tokage",
  usage: "penguin",
  skills: "neko",
  sessions: "tonkatsu",
  rules: "nisetsumuri",
  tools: "ebifurai",
  settings: "tapioca",
  logs: "zassou"
}

const previewCharacters = [
  "shirokuma",
  "penguin",
  "tonkatsu",
  "neko",
  "tokage",
  "ebifurai"
]

// Toast 消息的情绪小贴纸：按消息类型匹配不同角落小伙伴。
const sumikkoToastIcons = {
  info: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><circle cx="10" cy="9" r="3.4" fill="#fffdf7" stroke="#5c4a3e" stroke-width="1.6"/><circle cx="22" cy="9" r="3.4" fill="#fffdf7" stroke="#5c4a3e" stroke-width="1.6"/><path d="M6.5 21c0-7.6 3.8-12 9.5-12s9.5 4.4 9.5 12c0 5.2-3.5 8-9.5 8s-9.5-2.8-9.5-8Z" fill="#fffdf7" stroke="#5c4a3e" stroke-width="1.6"/><circle cx="12.6" cy="17.2" r="1.2" fill="#4b3d33"/><circle cx="19.4" cy="17.2" r="1.2" fill="#4b3d33"/><ellipse cx="16" cy="19" rx="1.5" ry="1" fill="#5c4a3e"/></svg>`,
  success: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><path d="M16 15c-1-4.5-5.2-7.5-7.6-6.2-2.2 1.2-1 6.5 4.4 8.8M16 15c1-4.5 5.2-7.5 7.6-6.2 2.2 1.2 1 6.5-4.4 8.8" fill="#a8d59b" stroke="#5c4a3e" stroke-width="1.6" stroke-linejoin="round"/><ellipse cx="16" cy="21.5" rx="6.6" ry="5.8" fill="#9bc98c" stroke="#5c4a3e" stroke-width="1.6"/><path d="M12.8 20.6q.9-1.1 1.8 0M17.4 20.6q.9-1.1 1.8 0" stroke="#4b3d33" stroke-width="1.3" stroke-linecap="round"/><path d="M14.4 23q1.6 1.5 3.2 0" stroke="#4b3d33" stroke-width="1.3" stroke-linecap="round"/></svg>`,
  warning: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><path d="M7 21.5c0-7.5 3.6-12 9-12s9 4.5 9 12c0 5-3.4 7.5-9 7.5s-9-2.5-9-7.5Z" fill="#c9e2c3" stroke="#5c4a3e" stroke-width="1.6"/><ellipse cx="16" cy="24.8" rx="5.8" ry="3.4" fill="#fffdf7"/><circle cx="12.8" cy="17.2" r="1.2" fill="#4b3d33"/><circle cx="19.2" cy="17.2" r="1.2" fill="#4b3d33"/><ellipse cx="16" cy="19.4" rx="2.2" ry="1.3" fill="#eab94f" stroke="#5c4a3e" stroke-width="1.2"/></svg>`,
  error: `<svg viewBox="0 0 32 32" width="22" height="22" fill="none" aria-hidden="true"><path d="M7.5 15c-.5-2.6 1-5 3.2-5.6 1.5-1.8 3.6-2.4 5.3-2.2 1.7-.2 3.8.4 5.3 2.2 2.2.6 3.7 3 3.2 5.6 1.3 2 1.3 4.6.2 6.6.4 2.6-1.2 5-3.8 5.6-1.7 1.4-3.6 1.6-4.9 1.5-1.3.1-3.2-.1-4.9-1.5-2.6-.6-4.2-3-3.8-5.6-1.1-2-1.1-4.6.2-6.6Z" fill="#d8a264" stroke="#5c4a3e" stroke-width="1.6" stroke-linejoin="round"/><circle cx="12.8" cy="16.8" r="1.2" fill="#4b3d33"/><circle cx="19.2" cy="16.8" r="1.2" fill="#4b3d33"/><ellipse cx="16" cy="19.6" rx="2.4" ry="1.6" fill="#f3b6ba" stroke="#5c4a3e" stroke-width="1.2"/></svg>`
}

export const sumikkoTheme = {
  id: "sumikko",
  group: "featured",
  label: "角落生物",
  description: "暖奶油绘本治愈配色",
  baseMode: "light",
  swatches: ["#fbf7ee", "#eaf4f6", "#68a4b2"],
  // 角落生物绘本色板：淡天蓝、抹茶绿、奶油黄、粉圆粉、淡紫蜗牛、焦糖炸猪排。
  chartPalette: [
    "#68a4b2",
    "#7fb691",
    "#d8a84e",
    "#d48a94",
    "#9c8cb8",
    "#c98e5c",
    "#78a6c8",
    "#a8b878"
  ],
  toast: sumikkoToastIcons,
  slots: {
    // 主题选择器
    "picker.trigger": {
      component: Character,
      props: { name: "shirokuma", size: 20 },
      replace: true
    },
    "picker.preview": {
      placement: "preview",
      items: previewCharacters.map((name) => ({
        component: Character,
        props: { name, size: 18 }
      }))
    },
    // 侧边栏导航项右侧轻度探出
    "sidebar.nav": ({ viewId } = {}) => ({
      component: Character,
      props: { name: viewCharacterMap[viewId] || "shirokuma", size: 20 }
    }),
    // 工具中心卡片网格末尾自然补位（文档流内，随列表滚动不悬浮）
    "tools.grid-tail": {
      component: ToolsCard,
      props: {},
      placement: "grid-card"
    },
    // 日历右侧当日事项卡原生背景图标位
    "calendar.agenda-icon": {
      component: Character,
      props: { name: "shirokuma", size: 48 },
      replace: true
    },
    // 各业务页面文档流内留白区的伴随小签（点击可切换小伙伴）
    "page.accent": ({ viewId, align } = {}) => {
      const noteMap = {
        providers: "悄悄守着你的模型通道",
        usage: "一起核对每一笔用量",
        skills: "帮你在角落收好技能",
        sessions: "翻看旧对话也很安心",
        rules: "背着规则手册慢慢走",
        settings: "排排坐调好每一项设置",
        logs: "元气满满守护运行日志"
      }
      return {
        component: PageChip,
        props: {
          character: viewCharacterMap[viewId] || "shirokuma",
          note: noteMap[viewId] || ""
        },
        placement: align === "end" ? "inline-end" : ""
      }
    },
    // 空状态躲角落插画
    "empty.sessions": {
      component: Scene,
      props: {
        scene: "empty",
        character: "tonkatsu",
        caption: "角落里安安静静，还没有找到相关会话"
      },
      placement: "empty"
    },
    "empty.skills": {
      component: Scene,
      props: {
        scene: "empty",
        character: "neko",
        caption: "猫咪在角落等你放进第一个技能"
      },
      placement: "empty"
    },
    "empty.rules": {
      component: Scene,
      props: {
        scene: "empty",
        character: "nisetsumuri",
        caption: "伪蜗牛背着空白笔记本在角落发呆"
      },
      placement: "empty"
    },
    "empty.logs": {
      component: Scene,
      props: {
        scene: "empty",
        character: "penguin",
        caption: "这里风平浪静，暂时没有新日志"
      },
      placement: "empty"
    },
    // 公告弹窗叠叠乐头图
    "modal.announcement-decor": {
      component: Scene,
      props: { scene: "stack", width: 146, height: 96 },
      placement: "modal-decor",
      replace: true
    },
    // 加载态动效
    "loading.global": {
      component: Character,
      props: { name: "shirokuma", size: 26 },
      replace: true,
      animation: "bob"
    },
    "loading.usage": {
      component: Character,
      props: { name: "penguin", size: 26 },
      replace: true,
      animation: "bob"
    }
  }
}
