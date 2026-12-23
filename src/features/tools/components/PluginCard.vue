<template>
  <article
    class="plugin-card"
    :class="{
      'is-installed': mode === 'catalog' && item.installed,
      'is-disabled': mode !== 'catalog' && !item.enabled
    }"
    tabindex="0"
    @click="$emit('open-detail')"
    @keydown.enter="$emit('open-detail')"
  >
    <div class="plugin-card-top">
      <span class="plugin-card-icon" aria-hidden="true">
        <img :src="logoUrl" alt="" class="plugin-logo-img" />
      </span>
      <div class="plugin-card-title-group">
        <div class="plugin-card-title-row">
          <span class="plugin-card-name">{{ item.name }}</span>
          <span class="plugin-version-tag">v{{ item.version }}</span>
        </div>
      </div>

      <div class="plugin-card-top-right">
        <template v-if="mode === 'catalog'">
          <span v-if="hasUpdate" class="plugin-status-pill is-primary">
            可更新 v{{ item.installedVersion }} → v{{ item.version }}
          </span>
          <span
            v-else-if="item.installed"
            class="plugin-status-pill is-success"
          >
            <span class="plugin-status-dot" />
            已安装
          </span>
          <span v-else class="plugin-status-pill is-muted">未安装</span>
        </template>
        <template v-else>
          <span
            class="plugin-status-pill"
            :class="item.enabled ? 'is-success' : 'is-muted'"
          >
            <span class="plugin-status-dot" />
            {{ item.enabled ? "已启用" : "已禁用" }}
          </span>
        </template>

        <button
          v-if="mode !== 'catalog'"
          class="plugin-switch"
          :class="{ 'is-checked': item.enabled }"
          type="button"
          role="switch"
          :aria-checked="item.enabled"
          :aria-label="`${item.enabled ? '禁用' : '启用'}${item.name}`"
          :title="item.enabled ? '点击禁用插件' : '点击启用插件'"
          :disabled="locked"
          @click.stop="$emit('toggle-enabled')"
        >
          <span class="plugin-switch-thumb" />
        </button>
      </div>
    </div>

    <p class="plugin-card-desc">
      {{ item.description || "暂无描述" }}
    </p>

    <div v-if="tags.length" class="plugin-card-tags">
      <span v-for="tag in tags" :key="tag" class="plugin-tag-chip">
        {{ tag }}
      </span>
    </div>

    <PluginDownloadControls
      v-if="downloadState"
      :plugin-name="item.name"
      :state="downloadState"
      :installed="mode === 'catalog' ? item.installed : true"
      :can-start="canStartRemote"
      :pending="pending"
      block
      @start="$emit('install-remote')"
      @pause="$emit('pause-download')"
      @cancel="$emit('cancel-download')"
    />

    <footer class="plugin-card-footer">
      <div class="plugin-card-footer-left">
        <span
          v-if="item.permissions?.length"
          class="plugin-perm-summary"
          :title="item.permissions.join(', ')"
        >
          <ShieldCheck :size="13" class="plugin-perm-icon" aria-hidden="true" />
          <span class="plugin-perm-text"
            >{{ item.permissions.length }} 项权限</span
          >
        </span>
        <span v-else class="plugin-card-id plugin-mono">{{ item.id }}</span>
      </div>
      <div class="plugin-card-actions" @click.stop>
        <template v-if="mode === 'catalog'">
          <button
            v-if="item.installed && installedEnabled"
            class="plugin-card-btn"
            type="button"
            @click="$emit('open-plugin')"
          >
            <ExternalLink :size="14" />
            <span>打开</span>
          </button>
          <button
            v-if="item.installed"
            class="plugin-card-btn is-danger"
            type="button"
            :disabled="locked"
            @click="$emit('request-uninstall')"
          >
            <Trash2 :size="14" />
            <span>删除</span>
          </button>
          <button
            v-if="
              catalogSource === 'local' &&
              !item.downloadOnly &&
              (!item.installed || hasUpdate || isDev)
            "
            class="plugin-card-btn"
            :class="{ 'is-primary': !item.installed || hasUpdate }"
            type="button"
            :disabled="locked || !item.localReady"
            :title="
              item.localReady
                ? '从本地构建产物或 ZIP 包安装'
                : '请先在本地仓库构建或打包该插件'
            "
            @click="$emit('install-local')"
          >
            <RotateCw v-if="item.installed && !hasUpdate" :size="14" />
            <Download v-else :size="14" />
            <span>{{
              !item.installed ? "本地安装" : hasUpdate ? "更新" : "重新安装"
            }}</span>
          </button>
          <PluginDownloadControls
            v-else-if="
              !downloadState && canStartRemote && (!item.installed || hasUpdate)
            "
            :plugin-name="item.name"
            :state="null"
            :installed="item.installed"
            :can-start="true"
            :pending="pending"
            @start="$emit('install-remote')"
            @pause="$emit('pause-download')"
            @cancel="$emit('cancel-download')"
          />
          <button
            v-else-if="
              isDev && !downloadState && canStartRemote && item.installed
            "
            class="plugin-card-btn"
            type="button"
            :disabled="locked"
            title="开发环境下重新下载并覆盖安装当前版本"
            @click="$emit('install-remote')"
          >
            <RotateCw :size="14" />
            <span>重新安装</span>
          </button>
        </template>

        <template v-else>
          <button
            class="plugin-icon-btn is-danger"
            type="button"
            :title="`删除${item.name}`"
            :aria-label="`删除${item.name}`"
            :disabled="locked"
            @click="$emit('request-uninstall')"
          >
            <Trash2 :size="15" />
          </button>
          <button
            class="plugin-card-btn"
            type="button"
            aria-haspopup="dialog"
            @click="$emit('open-detail')"
          >
            <span>详情</span>
          </button>
          <button
            v-if="item.enabled"
            class="plugin-card-btn is-primary"
            type="button"
            @click="$emit('open-plugin')"
          >
            <ExternalLink :size="14" />
            <span>打开</span>
          </button>
        </template>
      </div>
    </footer>
  </article>
</template>

<script setup>
import { computed } from "vue"
import {
  Download,
  ExternalLink,
  RotateCw,
  ShieldCheck,
  Trash2
} from "lucide-vue-next"
import PluginDownloadControls from "./PluginDownloadControls.vue"

const isDev = import.meta.env.DEV

const props = defineProps({
  item: { type: Object, required: true },
  mode: { type: String, default: "catalog" },
  logoUrl: { type: String, default: "" },
  catalogSource: { type: String, default: "remote" },
  installedEnabled: { type: Boolean, default: false },
  hasUpdate: { type: Boolean, default: false },
  downloadState: { type: Object, default: null },
  pending: { type: Boolean, default: false },
  locked: { type: Boolean, default: false }
})

defineEmits([
  "open-detail",
  "open-plugin",
  "install-local",
  "install-remote",
  "pause-download",
  "cancel-download",
  "toggle-enabled",
  "request-uninstall"
])

const canStartRemote = computed(
  () =>
    props.mode === "catalog" &&
    props.catalogSource === "remote" &&
    Boolean(props.item.downloadUrl)
)

const tags = computed(() => {
  if (!Array.isArray(props.item?.tags)) return []
  return props.item.tags
    .map((tag) => String(tag || "").trim())
    .filter(Boolean)
    .slice(0, 3)
})
</script>

<style scoped lang="less">
.plugin-card {
  display: flex;
  min-width: 0;
  flex-direction: column;
  gap: 12px;
  padding: 16px 18px;
  border: 1px solid var(--color-line);
  border-radius: 12px;
  background: var(--color-panel);
  cursor: pointer;
  outline: none;
  transition:
    border-color 0.16s ease,
    box-shadow 0.16s ease,
    transform 0.16s ease;

  &:hover,
  &:focus-visible {
    border-color: var(--color-primary);
    box-shadow: var(--shadow-panel);
    transform: translateY(-1px);
  }

  &.is-disabled {
    .plugin-card-icon,
    .plugin-card-desc {
      opacity: 0.6;
    }
  }

  .plugin-card-top {
    display: flex;
    min-width: 0;
    align-items: flex-start;
    gap: 12px;

    .plugin-card-icon {
      display: inline-flex;
      width: 44px;
      height: 44px;
      flex: none;
      align-items: center;
      justify-content: center;
      overflow: hidden;
      border-radius: 11px;
      background: var(--color-panel-soft);

      .plugin-logo-img {
        display: block;
        width: 100%;
        height: 100%;
        object-fit: contain;
      }
    }

    .plugin-card-title-group {
      display: flex;
      min-width: 0;
      flex: 1;
      flex-direction: column;
      gap: 5px;

      .plugin-card-title-row {
        display: flex;
        min-width: 0;
        align-items: center;
        gap: 8px;

        .plugin-card-name {
          min-width: 0;
          overflow: hidden;
          color: var(--color-text);
          font-size: var(--font-size-base);
          text-overflow: ellipsis;
          white-space: nowrap;
        }

        .plugin-version-tag {
          flex: none;
          padding: 1px 7px;
          border-radius: 999px;
          background: var(--color-panel-soft);
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
        }
      }

      .plugin-card-status-row {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
      }
    }

    .plugin-switch {
      position: relative;
      display: inline-flex;
      width: 38px;
      height: 22px;
      flex: none;
      align-items: center;
      padding: 2px;
      border: 1px solid var(--color-line-strong);
      border-radius: 999px;
      background: var(--color-panel-soft);
      cursor: pointer;
      transition:
        background-color 0.16s ease,
        border-color 0.16s ease;

      .plugin-switch-thumb {
        width: 16px;
        height: 16px;
        border-radius: 50%;
        background: var(--color-text-soft);
        transition:
          transform 0.16s ease,
          background-color 0.16s ease;
      }

      &.is-checked {
        border-color: var(--color-primary-solid);
        background: var(--color-primary-solid);

        .plugin-switch-thumb {
          background: #ffffff;
          transform: translateX(16px);
        }
      }

      &:disabled {
        cursor: not-allowed;
        opacity: 0.5;
      }
    }
  }

  .plugin-card-desc {
    display: -webkit-box;
    min-height: 40px;
    margin: 0;
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-sm);
    line-height: 1.5;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  .plugin-card-tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;

    .plugin-tag-chip {
      padding: 2px 8px;
      border: 1px solid var(--color-line);
      border-radius: 6px;
      background: var(--color-panel-soft);
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
    }

    .plugin-perm-summary {
      display: inline-flex;
      align-items: center;
      gap: 4px;
      padding: 2px 8px;
      border-radius: 6px;
      background: var(--color-panel-soft);
      color: var(--color-text-soft);
      font-size: var(--font-size-xs);
    }
  }

  .plugin-card-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    margin-top: auto;
    padding-top: 10px;
    border-top: 1px solid var(--color-line);

    .plugin-card-footer-left {
      display: flex;
      min-width: 0;
      align-items: center;
      gap: 6px;

      .plugin-perm-summary {
        display: inline-flex;
        flex: none;
        align-items: center;
        justify-content: center;
        gap: 4px;
        height: 24px;
        padding: 0 8px;
        border: 1px solid var(--color-line);
        border-radius: 6px;
        background: var(--color-panel-soft);
        color: var(--color-text-soft);
        font-size: var(--font-size-xs);
        line-height: 1;
        white-space: nowrap;

        .plugin-perm-icon {
          display: block;
          flex: none;
        }

        .plugin-perm-text {
          line-height: 1;
        }
      }
    }

    .plugin-card-id {
      min-width: 0;
      overflow: hidden;
      color: var(--color-text-soft);
      font-size: var(--font-size-xs);
      text-overflow: ellipsis;
      white-space: nowrap;
    }

    .plugin-card-actions {
      display: flex;
      flex: none;
      align-items: center;
      gap: 6px;
    }
  }

  .plugin-card-top-right {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
  }

  .plugin-status-pill {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    padding: 1px 8px;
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
  }

  .plugin-card-btn {
    display: inline-flex;
    flex: none;
    height: 30px;
    align-items: center;
    justify-content: center;
    gap: 5px;
    padding: 0 11px;
    border: 1px solid var(--color-line-strong);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-xs);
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

    &:disabled {
      cursor: not-allowed;
      opacity: 0.5;
    }
  }

  .plugin-icon-btn {
    display: inline-flex;
    width: 30px;
    height: 30px;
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

    &.is-danger:hover:not(:disabled) {
      border-color: var(--color-danger-line);
      background: var(--color-danger-soft);
      color: var(--color-danger);
    }

    &:disabled {
      cursor: not-allowed;
      opacity: 0.5;
    }
  }
}
</style>
