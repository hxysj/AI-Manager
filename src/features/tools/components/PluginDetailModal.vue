<template>
  <BaseModal class="plugin-detail-modal" @close="$emit('close')">
    <template #header>
      <div class="plugin-detail-header">
        <div class="plugin-detail-icon" aria-hidden="true">
          <img
            v-if="logoUrl"
            :src="logoUrl"
            alt=""
            class="plugin-detail-logo"
          />
          <Blocks v-else :size="22" />
        </div>
        <div class="plugin-detail-heading">
          <div class="plugin-detail-title-row">
            <h2 class="plugin-detail-title">{{ detail.name }}</h2>
            <span
              v-if="detail.installed"
              class="plugin-status-pill"
              :class="detail.enabled ? 'is-success' : 'is-muted'"
            >
              <span class="plugin-status-dot" />
              {{ detail.enabled ? "已启用" : "已禁用" }}
            </span>
            <span v-else class="plugin-status-pill is-muted">未安装</span>
            <span v-if="hasUpdate" class="plugin-status-pill is-primary">
              v{{ detail.installedVersion }} → v{{ detail.catalogVersion }}
            </span>
            <span
              v-if="isDev && detail.devUrl"
              class="plugin-status-pill is-primary"
            >
              开发模式
            </span>
          </div>
          <div class="plugin-detail-subrow">
            <span class="plugin-mono">{{ detail.id }}</span>
            <span class="plugin-sep" aria-hidden="true">·</span>
            <span>v{{ detail.version }}</span>
            <template v-if="detail.tags?.length">
              <span class="plugin-sep" aria-hidden="true">·</span>
              <span
                v-for="tag in detail.tags"
                :key="tag"
                class="plugin-tag-pill"
              >
                {{ tag }}
              </span>
            </template>
          </div>
        </div>
        <button
          class="plugin-icon-btn"
          type="button"
          aria-label="关闭插件详情"
          @click="$emit('close')"
        >
          <X :size="18" aria-hidden="true" />
        </button>
      </div>
    </template>

    <div class="plugin-detail-panel">
      <div class="plugin-detail-body">
        <p v-if="detail.description" class="plugin-detail-desc">
          {{ detail.description }}
        </p>

        <section
          v-if="detail.changelog"
          class="plugin-detail-section"
          :class="{ 'is-update': hasUpdate }"
        >
          <h3 class="plugin-detail-section-title">
            <span>
              {{
                hasUpdate ? `${detail.catalogVersion} 更新日志` : "版本更新日志"
              }}
            </span>
            <span v-if="hasUpdate" class="plugin-detail-section-count">
              新版本
            </span>
          </h3>
          <div class="plugin-changelog">{{ detail.changelog }}</div>
        </section>

        <!-- 下载控件只负责进行中的进度与暂停/取消/重试；安装与更新入口统一放在底部操作区。 -->
        <PluginDownloadControls
          v-if="downloadState"
          :plugin-name="detail.name"
          :state="downloadState"
          :installed="detail.installed"
          :pending="pending"
          block
          @start="$emit('install-remote')"
          @pause="$emit('pause-download')"
          @cancel="$emit('cancel-download')"
        />

        <section class="plugin-detail-section">
          <h3 class="plugin-detail-section-title">基本信息</h3>
          <dl class="plugin-meta-grid">
            <div class="plugin-meta-cell">
              <dt>插件 ID</dt>
              <dd class="plugin-mono">{{ detail.id }}</dd>
            </div>
            <div class="plugin-meta-cell">
              <dt>仓库版本</dt>
              <dd>v{{ detail.catalogVersion || detail.version }}</dd>
            </div>
            <div class="plugin-meta-cell">
              <dt>已安装版本</dt>
              <dd>
                {{
                  detail.installed ? `v${detail.installedVersion}` : "未安装"
                }}
              </dd>
            </div>
            <div class="plugin-meta-cell">
              <dt>安装来源</dt>
              <dd>{{ formatSourceLabel(detail.source) }}</dd>
            </div>
            <div class="plugin-meta-cell">
              <dt>宿主 API 版本</dt>
              <dd>v{{ detail.apiVersion || 1 }}</dd>
            </div>
            <div class="plugin-meta-cell">
              <dt>最低应用版本</dt>
              <dd>{{ detail.minAppVersion || "无要求" }}</dd>
            </div>
            <div v-if="detail.releaseTag" class="plugin-meta-cell">
              <dt>发布标签</dt>
              <dd class="plugin-mono">{{ detail.releaseTag }}</dd>
            </div>
            <div v-if="detail.installedAt" class="plugin-meta-cell">
              <dt>安装时间</dt>
              <dd>{{ formatInstalledAt(detail.installedAt) }}</dd>
            </div>
          </dl>
        </section>

        <section class="plugin-detail-section">
          <h3 class="plugin-detail-section-title">
            <span>权限与安全</span>
            <span class="plugin-detail-section-count">
              {{ detail.permissions.length }}
            </span>
          </h3>
          <div v-if="detail.permissions.length" class="plugin-perm-list">
            <div
              v-for="perm in detail.permissions"
              :key="perm"
              class="plugin-perm-item"
              :class="{ 'is-elevated': perm === 'backend.process' }"
            >
              <ShieldAlert
                v-if="perm === 'backend.process'"
                :size="16"
                class="plugin-perm-icon is-warning"
              />
              <ShieldCheck v-else :size="16" class="plugin-perm-icon" />
              <div class="plugin-perm-copy">
                <div class="plugin-perm-head">
                  <span class="plugin-perm-title">
                    {{ permissionTitle(perm) }}
                  </span>
                  <span class="plugin-perm-code plugin-mono">{{ perm }}</span>
                </div>
                <span class="plugin-perm-desc">
                  {{ permissionDescription(perm) }}
                </span>
              </div>
            </div>
          </div>
          <p v-else class="plugin-detail-muted">
            该插件不申请任何额外系统或模型权限，仅在沙箱视图中独立运行。
          </p>
        </section>

        <section v-if="isDev && detail.installed" class="plugin-detail-section">
          <h3 class="plugin-detail-section-title">运行与开发调试</h3>
          <div class="plugin-runtime-box">
            <div class="plugin-runtime-row">
              <span class="plugin-runtime-label">本地入口</span>
              <span class="plugin-runtime-value plugin-mono">
                {{ detail.entryUrl || "—" }}
              </span>
            </div>
            <div class="plugin-dev-editor">
              <label for="plugin-detail-dev-url" class="plugin-runtime-label">
                开发地址
              </label>
              <input
                id="plugin-detail-dev-url"
                v-model.trim="localDevUrl"
                class="plugin-input"
                type="text"
                placeholder="输入本机 Vite 调试地址（留空则使用已安装包）"
              />
              <button
                class="plugin-btn is-primary"
                type="button"
                :disabled="locked"
                @click="$emit('save-dev-url', localDevUrl)"
              >
                应用
              </button>
              <button
                v-if="detail.devUrl"
                class="plugin-btn"
                type="button"
                :disabled="locked"
                @click="handleClearDevUrl"
              >
                恢复安装包
              </button>
            </div>
          </div>
        </section>
      </div>

      <footer
        v-if="detail.installed || detail.canInstallLocal || canInstallRemote"
        class="plugin-detail-actions"
      >
        <div class="plugin-detail-actions-left">
          <button
            v-if="detail.installed"
            class="plugin-btn is-danger"
            type="button"
            :disabled="locked"
            @click="$emit('request-uninstall')"
          >
            <Trash2 :size="15" />
            <span>删除插件</span>
          </button>
        </div>

        <div class="plugin-detail-actions-right">
          <button
            v-if="detail.installed"
            class="plugin-btn"
            type="button"
            :disabled="locked"
            @click="$emit('toggle-enabled')"
          >
            <span>{{ detail.enabled ? "禁用" : "启用" }}</span>
          </button>

          <button
            v-if="detail.canInstallLocal"
            class="plugin-btn"
            :class="{ 'is-primary': !detail.installed || hasUpdate }"
            type="button"
            :disabled="locked || !detail.localReady"
            :title="
              detail.localReady
                ? '从本地构建产物或 ZIP 包安装'
                : '请先在本地仓库构建或打包该插件'
            "
            @click="$emit('install-local')"
          >
            <Download :size="15" />
            <span>
              {{
                !detail.installed
                  ? "本地安装"
                  : hasUpdate
                    ? "本地更新"
                    : "重新安装"
              }}
            </span>
          </button>

          <!-- 只有未安装或仓库版本号变化时，才在底部提供安装/更新入口。 -->
          <button
            v-if="canInstallRemote && (!detail.installed || hasUpdate)"
            class="plugin-btn is-primary"
            type="button"
            :disabled="locked"
            @click="$emit('install-remote')"
          >
            <Download :size="15" />
            <span>
              {{ hasUpdate ? `更新到 v${detail.catalogVersion}` : "安装插件" }}
            </span>
          </button>

          <button
            v-if="detail.installed && detail.enabled"
            class="plugin-btn"
            :class="{ 'is-primary': !canInstallRemote || !hasUpdate }"
            type="button"
            @click="$emit('open-plugin')"
          >
            <ExternalLink :size="15" />
            <span>打开插件</span>
          </button>
        </div>
      </footer>
    </div>
  </BaseModal>
</template>

<script setup>
import { computed, ref, watch } from "vue"
import {
  Blocks,
  Download,
  ExternalLink,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  X
} from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import PluginDownloadControls from "./PluginDownloadControls.vue"

const props = defineProps({
  detail: { type: Object, required: true },
  logoUrl: { type: String, default: "" },
  downloadState: { type: Object, default: null },
  pending: { type: Boolean, default: false },
  locked: { type: Boolean, default: false },
  isDev: { type: Boolean, default: false }
})

const emit = defineEmits([
  "close",
  "open-plugin",
  "install-local",
  "install-remote",
  "pause-download",
  "cancel-download",
  "toggle-enabled",
  "save-dev-url",
  "request-uninstall"
])

const localDevUrl = ref(props.detail.devUrl || "")

watch(
  () => [props.detail.id, props.detail.devUrl],
  ([, devUrl]) => {
    localDevUrl.value = devUrl || ""
  }
)

const hasUpdate = computed(() =>
  Boolean(
    props.detail.installed &&
    props.detail.catalogVersion &&
    props.detail.installedVersion &&
    props.detail.catalogVersion !== props.detail.installedVersion
  )
)

// 仅远程目录且带下载地址时可发起下载；本地目录走底部的本地安装按钮。
const canInstallRemote = computed(() =>
  Boolean(!props.detail.canInstallLocal && props.detail.downloadUrl)
)

const permissionMeta = {
  "system.openExternal": {
    title: "打开外部链接",
    desc: "允许调用系统默认浏览器打开外部链接"
  },
  "system.saveFile": {
    title: "保存文件",
    desc: "允许弹出文件保存对话框选择导出路径"
  },
  "desktop.badge": {
    title: "悬浮窗角标",
    desc: "允许插件在悬浮窗显示未读数量"
  },
  "files.drop": {
    title: "文件拖拽",
    desc: "允许接收当前插件区域的本机拖拽文件路径"
  },
  "system.notifications": {
    title: "系统通知",
    desc: "允许插件发送系统通知"
  },
  "system.selectFiles": {
    title: "选择本地文件",
    desc: "允许用户选择本机文件"
  },
  "system.selectDirectory": {
    title: "选择本地目录",
    desc: "允许用户选择本地目录"
  },
  "system.openPath": {
    title: "打开本地路径",
    desc: "允许在系统文件管理器中打开本地文件或目录"
  },
  "ai.context": {
    title: "读取模型状态",
    desc: "允许读取当前已配置的模型名称与可用状态（不含密钥）"
  },
  "ai.request": {
    title: "调用宿主模型网关",
    desc: "允许通过宿主模型网关发起流式 AI 对话与工具调用请求"
  },
  "storage.read": {
    title: "读取私有存储",
    desc: "允许读取当前插件私有隔离存储中的数据"
  },
  "storage.write": {
    title: "写入私有存储",
    desc: "允许写入和删除当前插件私有隔离存储中的数据"
  },
  "assistant.editor": {
    title: "助手编辑器联动",
    desc: "允许响应桌面助手发起的 JSON 读写联动请求"
  },
  "cli.paths": {
    title: "读取 CLI 目录",
    desc: "允许插件后端获取已配置 CLI 的安装状态与配置目录"
  },
  "codex.accounts": {
    title: "读取 Codex 账号",
    desc: "允许插件后端通过受控通道调用已登录的 Codex 官方账号能力"
  },
  "backend.process": {
    title: "运行本地后端进程",
    desc: "以当前用户权限运行插件自带的本地程序，仅安装可信来源的插件"
  }
}

function permissionTitle(code) {
  return permissionMeta[code]?.title || "受控扩展权限"
}

function permissionDescription(code) {
  return permissionMeta[code]?.desc || "宿主受控能力权限"
}

function formatSourceLabel(source) {
  if (source === "local") return "本地插件仓库"
  if (source === "remote") return "GitHub Release"
  if (source === "zip") return "本地 ZIP 包"
  return "未知来源"
}

function formatInstalledAt(timestamp) {
  const date = new Date(Number(timestamp || 0))
  if (Number.isNaN(date.getTime())) return "—"
  return date.toLocaleString("zh-CN")
}

function handleClearDevUrl() {
  localDevUrl.value = ""
  emit("save-dev-url", "")
}
</script>

<style scoped lang="less">
.plugin-detail-modal {
  :deep(.base-modal__panel) {
    width: min(740px, calc(100vw - 48px));
  }

  :deep(.base-modal__header) {
    padding: 18px 22px 16px;
    border-bottom: 1px solid var(--color-line);
  }

  :deep(.base-modal__content) {
    padding: 0;
  }

  .plugin-detail-header {
    display: flex;
    width: 100%;
    min-width: 0;
    align-items: flex-start;
    gap: 14px;

    .plugin-detail-icon {
      display: inline-flex;
      width: 48px;
      height: 48px;
      flex: none;
      align-items: center;
      justify-content: center;
      overflow: hidden;
      border-radius: 12px;
      background: var(--color-panel-soft);
      color: var(--color-primary);

      .plugin-detail-logo {
        display: block;
        width: 100%;
        height: 100%;
        object-fit: contain;
      }
    }

    .plugin-detail-heading {
      display: flex;
      min-width: 0;
      flex: 1;
      flex-direction: column;
      gap: 6px;

      .plugin-detail-title-row {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 8px;

        .plugin-detail-title {
          margin: 0;
          color: var(--color-text);
          font-size: var(--font-size-lg);
          line-height: 1.3;
        }
      }

      .plugin-detail-subrow {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        color: var(--color-text-muted);
        font-size: var(--font-size-xs);

        .plugin-sep {
          color: var(--color-text-soft);
        }

        .plugin-tag-pill {
          padding: 1px 7px;
          border: 1px solid var(--color-line);
          border-radius: 999px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
        }
      }
    }

    .plugin-icon-btn {
      display: inline-flex;
      width: 32px;
      height: 32px;
      flex: none;
      align-items: center;
      justify-content: center;
      padding: 0;
      border: 1px solid transparent;
      border-radius: 8px;
      background: transparent;
      color: var(--color-text-muted);
      cursor: pointer;
      transition:
        border-color 0.15s ease,
        background-color 0.15s ease,
        color 0.15s ease;

      &:hover {
        border-color: var(--color-line);
        background: var(--color-panel-soft);
        color: var(--color-text);
      }
    }
  }

  .plugin-status-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 2px 9px;
    border: 1px solid var(--color-line);
    border-radius: 999px;
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    white-space: nowrap;

    .plugin-status-dot {
      width: 6px;
      height: 6px;
      border-radius: 50%;
      background: currentColor;
    }

    &.is-success {
      border-color: var(--color-success-line);
      background: var(--color-success-soft);
      color: var(--color-success);
    }

    &.is-primary {
      border-color: var(--color-info-line);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &.is-muted {
      color: var(--color-text-soft);
    }
  }

  .plugin-mono {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    overflow-wrap: anywhere;
  }

  .plugin-detail-panel {
    display: flex;
    min-height: 0;
    flex: 1;
    flex-direction: column;
    overflow: hidden;

    .plugin-detail-body {
      display: flex;
      min-height: 0;
      flex: 1;
      flex-direction: column;
      gap: 18px;
      overflow: auto;
      padding: 18px 22px;

      .plugin-detail-desc {
        margin: 0;
        color: var(--color-text-muted);
        font-size: var(--font-size-sm);
        line-height: 1.65;
      }

      .plugin-detail-section {
        display: flex;
        flex-direction: column;
        gap: 10px;

        .plugin-detail-section-title {
          display: flex;
          align-items: center;
          gap: 8px;
          margin: 0;
          color: var(--color-text);
          font-size: var(--font-size-base);

          .plugin-detail-section-count {
            padding: 1px 8px;
            border-radius: 999px;
            background: var(--color-panel-soft);
            color: var(--color-text-muted);
            font-size: var(--font-size-xs);
          }
        }

        &.is-update {
          .plugin-detail-section-count {
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }

          .plugin-changelog {
            border-color: var(--color-primary);
          }
        }

        .plugin-changelog {
          margin: 0;
          padding: 12px 14px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel-soft);
          color: var(--color-text);
          font-size: var(--font-size-sm);
          line-height: 1.7;
          white-space: pre-wrap;
          overflow-wrap: anywhere;
        }

        .plugin-meta-grid {
          display: grid;
          grid-template-columns: repeat(2, minmax(0, 1fr));
          gap: 12px 16px;
          margin: 0;
          padding: 14px 16px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel-soft);

          .plugin-meta-cell {
            display: flex;
            min-width: 0;
            flex-direction: column;
            gap: 3px;

            dt {
              color: var(--color-text-soft);
              font-size: var(--font-size-xs);
            }

            dd {
              margin: 0;
              color: var(--color-text);
              font-size: var(--font-size-sm);
              overflow-wrap: anywhere;
            }
          }
        }

        .plugin-perm-list {
          display: flex;
          flex-direction: column;
          gap: 8px;

          .plugin-perm-item {
            display: flex;
            align-items: flex-start;
            gap: 10px;
            padding: 10px 14px;
            border: 1px solid var(--color-line);
            border-radius: 10px;
            background: var(--color-panel);

            &.is-elevated {
              border-color: var(--color-warning-line);
              background: var(--color-warning-soft);
            }

            .plugin-perm-icon {
              flex: none;
              margin-top: 2px;
              color: var(--color-primary);

              &.is-warning {
                color: var(--color-warning);
              }
            }

            .plugin-perm-copy {
              display: flex;
              min-width: 0;
              flex: 1;
              flex-direction: column;
              gap: 3px;

              .plugin-perm-head {
                display: flex;
                flex-wrap: wrap;
                align-items: center;
                gap: 8px;

                .plugin-perm-title {
                  color: var(--color-text);
                  font-size: var(--font-size-sm);
                }

                .plugin-perm-code {
                  padding: 1px 6px;
                  border: 1px solid var(--color-line);
                  border-radius: 5px;
                  background: var(--color-panel-soft);
                  color: var(--color-text-muted);
                  font-size: var(--font-size-xs);
                }
              }

              .plugin-perm-desc {
                color: var(--color-text-muted);
                font-size: var(--font-size-xs);
                line-height: 1.5;
              }
            }
          }
        }

        .plugin-detail-muted {
          margin: 0;
          padding: 12px 14px;
          border: 1px dashed var(--color-line);
          border-radius: 10px;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
        }

        .plugin-runtime-box {
          display: flex;
          flex-direction: column;
          gap: 10px;
          padding: 14px 16px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel-soft);

          .plugin-runtime-row {
            display: flex;
            align-items: center;
            gap: 10px;

            .plugin-runtime-value {
              min-width: 0;
              flex: 1;
              color: var(--color-text);
              font-size: var(--font-size-sm);
              overflow-wrap: anywhere;
            }
          }

          .plugin-dev-editor {
            display: flex;
            align-items: center;
            gap: 8px;
          }

          .plugin-runtime-label {
            width: 64px;
            flex: none;
            color: var(--color-text-muted);
            font-size: var(--font-size-sm);
          }

          .plugin-input {
            min-width: 0;
            flex: 1;
            height: 34px;
            padding: 0 10px;
            border: 1px solid var(--color-line-strong);
            border-radius: 8px;
            background: var(--color-panel);
            color: var(--color-text);
            font: inherit;
            font-size: var(--font-size-sm);
            outline: none;

            &:focus {
              border-color: var(--color-primary);
            }
          }
        }
      }
    }

    .plugin-detail-actions {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      padding: 14px 22px;
      border-top: 1px solid var(--color-line);
      background: var(--color-panel);

      .plugin-detail-actions-left,
      .plugin-detail-actions-right {
        display: flex;
        align-items: center;
        gap: 8px;
      }
    }
  }

  .plugin-btn {
    display: inline-flex;
    flex: none;
    height: 34px;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 0 13px;
    border: 1px solid var(--color-line-strong);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-sm);
    white-space: nowrap;
    transition:
      border-color 0.15s ease,
      background-color 0.15s ease,
      color 0.15s ease;

    &:hover:not(:disabled) {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &.is-primary {
      border-color: var(--color-primary-solid);
      background: var(--color-primary-solid);
      color: #ffffff;

      &:hover:not(:disabled) {
        opacity: 0.9;
      }
    }

    &.is-danger {
      color: var(--color-danger);

      &:hover:not(:disabled) {
        border-color: var(--color-danger);
        background: var(--color-danger-soft);
        color: var(--color-danger);
      }
    }

    &:disabled {
      cursor: not-allowed;
      opacity: 0.5;
    }
  }
}
</style>
