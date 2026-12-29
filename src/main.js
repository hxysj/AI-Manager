import { createApp } from "vue"
import "./styles/app.less"
import { installAppLogging, installRuntimeLogging } from "@/utils/app-logger"
import { installAssistantUiControl } from "@/features/assistant/ui-control"
import { readSavedTheme } from "@/constants/themes"

// 在异步加载页面前注册，启动失败和独立窗口的异常同样能够留存。
installRuntimeLogging()

// 所有业务窗口在同一入口安装界面工具，避免每个页面重复封装点击和输入。
function mountApp(app) {
  installAssistantUiControl(app)
  installAppLogging(app).mount("#app")
}

// 截图和贴图窗口不启动主面板，避免重复加载账号、翻译与全局业务监听。
if (new URLSearchParams(location.search).get("panel") === "screenshot") {
  document.documentElement.style.background = "transparent"
  document.body.style.background = "transparent"
  import("./features/screenshot/components/ScreenshotWindow/index.vue").then(
    ({ default: ScreenshotWindow }) => {
      mountApp(createApp(ScreenshotWindow))
    }
  )
} else if (
  new URLSearchParams(location.search).get("panel") === "translation"
) {
  document.documentElement.style.background = "transparent"
  document.body.style.background = "transparent"
  // 桌面翻译复用现有结果组件，不加载主面板、编辑器或设置页。
  document.documentElement.dataset.theme = readSavedTheme()
  import("./components/SelectionTranslator.vue").then(
    ({ default: SelectionTranslator }) => {
      mountApp(createApp(SelectionTranslator, { desktop: true }))
    }
  )
} else if (
  new URLSearchParams(location.search).get("panel") === "assistant-input"
) {
  document.documentElement.style.background = "transparent"
  document.body.style.background = "transparent"
  document.documentElement.dataset.theme = readSavedTheme()
  import("./features/assistant/components/DesktopInput.vue").then(
    ({ default: DesktopInput }) => {
      mountApp(createApp(DesktopInput))
    }
  )
} else if (
  new URLSearchParams(location.search).get("panel") === "quick-note-scratchpad"
) {
  document.documentElement.dataset.theme = readSavedTheme()
  document.documentElement.style.background = "transparent"
  document.body.style.background = "transparent"
  import("./features/quick-notes/components/QuickNoteScratchpad.vue").then(
    ({ default: QuickNoteScratchpad }) => {
      mountApp(createApp(QuickNoteScratchpad))
    }
  )
} else {
  // 悬浮窗在异步挂载 App.vue 前先置透明，避免首次加载闪出白底方块。
  if (new URLSearchParams(location.search).get("panel") === "quick-switch") {
    document.documentElement.classList.add("quick-switch-html")
    document.documentElement.style.background = "transparent"
    document.body.style.background = "transparent"
  }
  Promise.all([
    import("./App.vue"),
    import("element-plus"),
    import("element-plus/es/components/date-picker/style/css"),
    import("element-plus/es/components/input/style/css")
  ]).then(([{ default: App }, { ElDatePicker, ElInput }]) => {
    mountApp(createApp(App).use(ElDatePicker).use(ElInput))
  })
}
