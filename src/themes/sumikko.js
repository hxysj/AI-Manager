import { markRaw } from "vue"
import SumikkoCharacter from "@/components/SumikkoCharacter.vue"

const Character = markRaw(SumikkoCharacter)

// 每个主功能模块由一位角落小伙伴陪伴，侧边栏、页头与按钮保持角色一致。
const viewCharacterMap = {
  calendar: { name: "shirokuma", title: "白熊泡好热茶，陪你记录每一天" },
  providers: { name: "tokage", title: "蜥蜴悄悄替你守着模型服务商" },
  usage: { name: "penguin", title: "企鹅？正在帮你核对每一笔用量" },
  skills: { name: "neko", title: "猫咪帮你整理好每一项技能" },
  sessions: { name: "tonkatsu", title: "炸猪排陪你翻看历史会话" },
  rules: { name: "nisetsumuri", title: "伪蜗牛背着规则手册慢慢走" },
  tools: { name: "ebifurai", title: "炸虾尾在工具中心等你挑工具" },
  settings: { name: "tapioca", title: "粉圆们排排坐，陪你调好每一项设置" },
  logs: { name: "zassou", title: "杂草元气满满地守护运行日志" }
}

const previewCharacters = [
  "shirokuma",
  "penguin",
  "tonkatsu",
  "neko",
  "tokage",
  "ebifurai"
]

function makeCharacterSlot(name, size, extra = {}) {
  return {
    component: Character,
    props: { name, size },
    ...extra
  }
}

export const sumikkoTheme = {
  id: "sumikko",
  label: "角落生物",
  description: "暖奶油绘本治愈配色",
  baseMode: "light",
  swatches: ["#fbf7ee", "#eaf4f6", "#68a4b2"],
  slots: {
    "picker.trigger": makeCharacterSlot("shirokuma", 20, { replace: true }),
    "picker.preview": {
      placement: "preview",
      items: previewCharacters.map((name) => makeCharacterSlot(name, 18))
    },
    "sidebar.header": makeCharacterSlot("tapioca", 18, {
      title: "粉圆悄悄贴在标题旁",
      animation: "hover-hop"
    }),
    "sidebar.nav": ({ viewId } = {}) => {
      const target = viewCharacterMap[viewId] || viewCharacterMap.calendar
      return makeCharacterSlot(target.name, 20, {
        placement: "sidebar-nav"
      })
    },
    "sidebar.footer": makeCharacterSlot("zassou", 16, {
      title: "杂草陪你一起成长",
      animation: "hover-hop"
    }),
    "header.calendar": makeCharacterSlot("shirokuma", 26, {
      title: viewCharacterMap.calendar.title,
      replace: true,
      animation: "hover-hop"
    }),
    "header.providers": makeCharacterSlot("tokage", 26, {
      title: viewCharacterMap.providers.title,
      animation: "hover-hop"
    }),
    "header.usage": makeCharacterSlot("penguin", 28, {
      title: viewCharacterMap.usage.title,
      animation: "hover-hop"
    }),
    "header.skills": makeCharacterSlot("neko", 28, {
      title: viewCharacterMap.skills.title,
      animation: "hover-hop"
    }),
    "header.sessions": makeCharacterSlot("tonkatsu", 28, {
      title: viewCharacterMap.sessions.title,
      animation: "hover-hop"
    }),
    "header.rules": makeCharacterSlot("nisetsumuri", 28, {
      title: viewCharacterMap.rules.title,
      animation: "hover-hop"
    }),
    "header.tools": makeCharacterSlot("ebifurai", 28, {
      title: viewCharacterMap.tools.title,
      animation: "hover-hop"
    }),
    "header.settings": makeCharacterSlot("tapioca", 28, {
      title: viewCharacterMap.settings.title,
      animation: "hover-hop"
    }),
    "header.logs": makeCharacterSlot("zassou", 28, {
      title: viewCharacterMap.logs.title,
      animation: "hover-hop"
    }),
    "button.usage-sync": makeCharacterSlot("penguin", 18, {
      placement: "button",
      animation: "hover-hop"
    }),
    "button.usage-export": makeCharacterSlot("shirokuma", 18, {
      placement: "button",
      animation: "hover-hop"
    }),
    "button.skills-import": makeCharacterSlot("neko", 18, {
      placement: "button",
      animation: "hover-hop"
    }),
    "button.sessions-refresh": makeCharacterSlot("tonkatsu", 18, {
      placement: "button",
      animation: "hover-hop"
    }),
    "button.rules-create": makeCharacterSlot("nisetsumuri", 18, {
      placement: "button",
      animation: "hover-hop"
    }),
    "button.tools-plugins": makeCharacterSlot("ebifurai", 18, {
      placement: "button",
      animation: "hover-hop"
    }),
    "button.settings-update": makeCharacterSlot("tapioca", 18, {
      placement: "button",
      animation: "hover-hop"
    }),
    "button.providers-add": makeCharacterSlot("tokage", 19, {
      placement: "button",
      replace: true,
      animation: "hover-hop"
    }),
    "button.logs-refresh": makeCharacterSlot("zassou", 18, {
      placement: "button",
      animation: "hover-hop"
    }),
    "loading.global": makeCharacterSlot("shirokuma", 26, {
      replace: true,
      animation: "bob"
    }),
    "loading.usage": makeCharacterSlot("penguin", 26, {
      replace: true,
      animation: "bob"
    })
  }
}
