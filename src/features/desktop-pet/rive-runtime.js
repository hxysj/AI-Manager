import { RuntimeLoader } from "@rive-app/canvas"
import riveWasmUrl from "@rive-app/canvas/rive.wasm?url"

let configured = false

// 强制从本地打包资源加载 rive.wasm，避免桌面端离线或弱网环境下拉取 CDN 失败。
export function ensureRiveRuntime() {
  if (configured) return
  RuntimeLoader.setWasmUrl(riveWasmUrl)
  configured = true
}
