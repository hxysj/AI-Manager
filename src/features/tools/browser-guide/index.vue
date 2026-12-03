<template>
  <section class="browser-guide">
    <div class="connection-card">
      <div class="card-heading">
        <Compass :size="24" aria-hidden="true" />
        <div class="connection-copy">
          <h2 class="connection-title">Chrome 连接</h2>
          <p class="connection-status" aria-live="polite">
            <span
              class="status-dot"
              :class="{ connected: status.connected }"
            ></span>
            {{ statusText }}
          </p>
        </div>
      </div>
      <div v-if="status.available" class="actions">
        <label v-if="profiles.length" class="profile-picker">
          日常 Chrome 配置
          <select v-model="profile" :disabled="Boolean(busy)">
            <option value="">上次使用的配置</option>
            <option v-for="item in profiles" :key="item.id" :value="item.id">
              {{ item.name }}
            </option>
          </select>
        </label>
        <el-button :loading="busy === 'install'" @click="act('install')">
          在专用 Chrome 中自动安装
        </el-button>
        <el-button
          type="primary"
          :loading="busy === 'setup'"
          @click="act('setup')"
        >
          {{
            status.storeAvailable
              ? "在所选配置中打开安装页"
              : "打开所选配置的扩展页"
          }}
        </el-button>
        <el-button :disabled="Boolean(busy)" @click="act('directory')"
          >打开扩展目录</el-button
        >
        <el-button
          v-if="status.enabled"
          :disabled="Boolean(busy)"
          @click="act('disconnect')"
        >
          断开连接
        </el-button>
      </div>
      <p v-if="failure" role="alert" class="error-copy">{{ failure }}</p>
      <div v-if="status.available" class="setup-guide">
        <p class="guide-line">
          自动安装会启动使用独立用户目录的 Chrome。关闭专用 Chrome
          后，再点按钮即可重新打开并加载扩展。
        </p>
        <p v-if="status.storeAvailable" class="guide-line">
          在所选配置中打开商店安装页后，点击 Chrome 的「添加至 Chrome」并确认。
        </p>
        <p v-else class="guide-line">
          在所选配置的扩展页开启开发者模式，再点「加载已解压的扩展程序」。
          {{
            copied
              ? "已复制扩展目录，在文件夹选择框粘贴即可。"
              : "在文件夹选择框选择网页向导目录。"
          }}
        </p>
        <div v-if="directory" class="directory-row">
          <code class="directory-path">{{ directory }}</code>
          <el-button text :disabled="Boolean(busy)" @click="copyDirectory"
            >复制路径</el-button
          >
        </div>
        <p class="guide-line">
          打开要使用的网页，点击工具栏里的网页向导图标。侧栏打开后可以选模型、点选页面元素，也能查看当前域名的会话。
        </p>
      </div>
    </div>
  </section>
</template>

<script setup>
import { computed, onMounted, onUnmounted, ref } from "vue"
import { Compass } from "lucide-vue-next"
import { ElButton } from "element-plus"
import "element-plus/es/components/button/style/css"
import { request } from "@/api/request"

const status = ref({
  available: false,
  connected: false,
  enabled: false,
  storeAvailable: false
})
const directory = ref("")
const busy = ref("")
const failure = ref("")
const loaded = ref(false)
const copied = ref(false)
const profiles = ref([])
const profile = ref("")
const statusText = computed(() => {
  if (!loaded.value) return "正在检查连接"
  if (!status.value.available) return "当前系统未提供 Chrome 桌面连接"
  if (status.value.connected) return "已连接 Chrome 扩展"
  return status.value.enabled ? "等待 Chrome 扩展连接" : "尚未启用 Chrome 连接"
})

let timer
let checking = false

// 连接状态来自桌面桥接，扩展成功握手后自动刷新。
async function refresh() {
  if (checking) return
  checking = true
  try {
    status.value = await request("browser-guide:status")
    if (!loaded.value && status.value.available)
      profiles.value = await request("browser-guide:profiles")
  } catch (error) {
    failure.value = error.message || String(error)
  } finally {
    loaded.value = true
    checking = false
  }
}

async function act(action) {
  if (busy.value) return
  busy.value = action
  failure.value = ""
  try {
    const result = await request(
      `browser-guide:${action}`,
      action === "setup" ? { profile: profile.value } : undefined
    )
    if (result.directory) {
      directory.value = result.directory
      if (action === "setup" && result.installSource === "directory")
        await copyDirectory()
    }
    await refresh()
  } catch (error) {
    failure.value = error.message || String(error)
  } finally {
    busy.value = ""
  }
}

async function copyDirectory() {
  try {
    await navigator.clipboard.writeText(directory.value)
    copied.value = true
  } catch (error) {
    failure.value = error.message || String(error)
  }
}

onMounted(() => {
  void refresh()
  timer = setInterval(refresh, 2500)
})
onUnmounted(() => clearInterval(timer))
</script>

<style scoped lang="less">
.browser-guide {
  padding: 18px;

  .connection-card {
    display: grid;
    gap: 14px;
    max-width: 760px;
    padding: 20px;
    border: 1px solid var(--el-border-color-light);
    border-radius: 12px;
    background: var(--el-bg-color);

    .card-heading {
      display: flex;
      align-items: center;
      gap: 12px;
      color: var(--el-text-color-primary);

      .connection-copy {
        .connection-title {
          margin: 0 0 4px;
          font-size: 17px;
        }

        .connection-status {
          display: flex;
          align-items: center;
          gap: 6px;
          margin: 0;
          color: var(--el-text-color-secondary);
          font-size: 13px;

          .status-dot {
            width: 7px;
            height: 7px;
            border-radius: 50%;
            background: var(--el-color-info);
          }

          .connected {
            background: var(--el-color-success);
          }
        }
      }
    }

    .actions {
      display: flex;
      flex-wrap: wrap;
      gap: 8px;

      .profile-picker {
        display: flex;
        flex-basis: 100%;
        align-items: center;
        gap: 10px;
        color: var(--el-text-color-secondary);

        select {
          max-width: 240px;
          padding: 5px 8px;
          border: 1px solid var(--el-border-color);
          border-radius: 5px;
          color: var(--el-text-color-primary);
          background: var(--el-bg-color);
        }
      }

      :deep(.el-button) {
        margin-left: 0;
      }
    }

    .error-copy {
      margin: 0;
      color: var(--el-color-danger);
    }

    .setup-guide {
      color: var(--el-text-color-secondary);
      line-height: 1.65;

      .guide-line {
        margin: 5px 0 0;
      }

      .directory-row {
        display: flex;
        align-items: center;
        flex-wrap: wrap;
        gap: 6px;

        .directory-path {
          overflow-wrap: anywhere;
        }
      }
    }
  }
}
</style>
