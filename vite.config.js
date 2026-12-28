import { fileURLToPath, URL } from "node:url"
import { defineConfig } from "vite"
import vue from "@vitejs/plugin-vue"
import * as vueCompiler from "vue/compiler-sfc"

const devPort = Number.parseInt(process.env.AI_MANAGER_DEV_PORT || "13134", 10)

export default defineConfig({
  base: "./",
  // 应用开发缓存独立保存；页面验证服务通过 cacheDir 使用各自的临时目录。
  cacheDir:
    process.env.AI_MANAGER_VITE_CACHE_DIR || "node_modules/.vite/ai-manager",
  // 热更新可能早于 buildStart，提前提供同版本编译器，避免初始化窗口期为空。
  plugins: [vue({ compiler: vueCompiler })],
  assetsInclude: ["**/*.riv"],
  resolve: {
    alias: {
      "@": fileURLToPath(new URL("./src", import.meta.url))
    }
  },
  server: {
    host: "127.0.0.1",
    port: Number.isFinite(devPort) ? devPort : 13134,
    // 直接启动渲染器时自动顺延；Tauri 启动器会先选好端口并传入环境变量。
    strictPort: Boolean(process.env.AI_MANAGER_DEV_PORT)
  },
  build: {
    chunkSizeWarningLimit: 2500
  }
})
