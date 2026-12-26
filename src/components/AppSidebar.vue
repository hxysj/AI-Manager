<template>
  <aside :class="['app-sidebar', { 'app-sidebar--collapsed': collapsed }]">
    <div class="app-sidebar__header">
      <button
        class="app-sidebar__logo-button"
        type="button"
        :aria-label="collapsed ? '展开侧边栏' : '收起侧边栏'"
        @click="$emit('toggle')"
      >
        <img class="app-sidebar__logo" :src="logoUrl" alt="Monkey Thief 图标" />
      </button>
      <span
        v-if="!collapsed"
        class="app-sidebar__title"
        @click="$emit('title-click')"
      >
        Monkey Thief
        <ThemeSlot name="sidebar.header" />
      </span>
      <button
        v-if="!collapsed"
        class="app-sidebar-assistant"
        type="button"
        title="打开 NOVA"
        aria-label="打开 NOVA"
        @click="$emit('open-assistant')"
      >
        <img class="app-sidebar-assistant-avatar" :src="novaAvatarUrl" alt="" />
      </button>
      <ThemePicker
        v-if="!collapsed"
        :theme-mode="themeMode"
        placement="bottom-start"
        button-class="app-sidebar__theme-toggle"
        @select="$emit('select-theme', $event)"
      />
    </div>

    <el-scrollbar
      class="app-sidebar-nav-scroll"
      view-class="app-sidebar__nav"
      tag="nav"
      aria-label="主导航"
      tabindex="0"
      :style="{ '--sidebar-nav-count': navItems.length }"
    >
      <button
        v-for="item in navItems"
        :key="item.id"
        :class="[
          'app-sidebar__nav-item',
          { 'app-sidebar__nav-item--active': activeView === item.id }
        ]"
        type="button"
        @click="$emit('select-view', item.id)"
      >
        <span class="app-sidebar__nav-icon">
          <component :is="item.icon" :size="17" :stroke-width="1.9" />
        </span>
        <span v-if="!collapsed" class="app-sidebar__nav-label">{{
          item.label
        }}</span>
        <span v-if="!collapsed" class="app-sidebar-nav-theme-slot">
          <ThemeSlot
            name="sidebar.nav"
            :context="{ viewId: item.id, active: activeView === item.id }"
          />
        </span>
      </button>
    </el-scrollbar>

    <footer class="app-sidebar-footer" :title="`当前版本：v${appVersion}`">
      <ThemeSlot v-if="!collapsed" name="sidebar.footer" />
      <span v-if="!collapsed">当前版本</span>
      <span>v{{ appVersion }}</span>
    </footer>
  </aside>
</template>

<script setup>
import { ElScrollbar } from "element-plus"
import "element-plus/es/components/scrollbar/style/css"
import ThemePicker from "@/components/ThemePicker.vue"
import ThemeSlot from "@/components/ThemeSlot.vue"
import logoUrl from "@/assets/ai-manager-logo.png?url"
import novaAvatarUrl from "@/assets/nova-avatar.webp?url"
// 版本号随应用构建配置更新，避免在界面中重复维护。
import { version as appVersion } from "../../package.json"

defineProps({
  activeView: {
    type: String,
    required: true
  },
  collapsed: {
    type: Boolean,
    required: true
  },
  navItems: {
    type: Array,
    required: true
  },
  themeMode: {
    type: String,
    default: "light"
  }
})

defineEmits([
  "toggle",
  "select-theme",
  "select-view",
  "title-click",
  "open-assistant"
])
</script>

<style scoped lang="less">
.app-sidebar {
  --sidebar-nav-item-min-height: 36px;
  --sidebar-nav-item-max-height: 48px;
  --sidebar-nav-gap: 5px;
  --sidebar-nav-padding: 16px;
  display: flex;
  width: 260px;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  overflow: hidden;
  border-right: 1px solid var(--color-line);
  background: var(--color-panel);
  transition: width 0.24s ease;

  &--collapsed {
    width: 86px;
  }

  &--collapsed &__header {
    justify-content: center;
    padding-right: 0;
    padding-left: 0;
  }

  &.app-sidebar--collapsed {
    .app-sidebar-nav-scroll {
      :deep(.app-sidebar__nav) {
        align-items: center;
        padding-right: 8px;
        padding-left: 8px;
      }
    }
  }

  &--collapsed &__nav-item {
    width: 48px;
    height: 48px;
    justify-content: center;
    padding: 0;
  }

  &--collapsed &__nav-item:hover {
    transform: none;
  }

  &--collapsed &__nav-item--active::before {
    left: -8px;
  }

  &__header {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    padding: 18px 18px 14px;
    border-bottom: 1px solid var(--color-line);
    .app-sidebar-assistant {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: center;
      width: 26px;
      height: 32px;
      margin-left: auto;
      padding: 0;
      border: 0;
      border-radius: 7px;
      background: transparent;
      color: var(--color-text-muted);
      cursor: pointer;
      &:hover {
        color: var(--color-primary);
        background: var(--color-primary-soft);
      }
      .app-sidebar-assistant-avatar {
        width: 22px;
        height: 22px;
        object-fit: contain;
      }
    }
  }

  &__logo-button {
    display: grid;
    padding: 0;
    border: 0;
    background: transparent;
    cursor: pointer;
  }

  &__logo {
    width: 34px;
    height: 34px;
    object-fit: contain;
  }

  &__title {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--color-text);
    cursor: pointer;
    font-size: var(--font-size-lg);
    font-weight: 600;
  }

  :deep(.app-sidebar__theme-toggle) {
    display: grid;
    width: 32px;
    height: 32px;
    flex: none;
    place-items: center;
    padding: 0;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--color-text-muted);
    cursor: pointer;
  }

  &:not(.app-sidebar--collapsed) :deep(.app-sidebar__theme-toggle) {
    margin-left: -8px;
  }

  :deep(.app-sidebar__theme-toggle:hover) {
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }

  :deep(.app-sidebar__theme-toggle svg) {
    display: block;
  }

  .app-sidebar-nav-scroll {
    flex: 1;
    min-height: 0;
    height: auto;
    --el-scrollbar-bg-color: var(--color-text-muted);
    --el-scrollbar-hover-bg-color: var(--color-text-muted);

    :deep(.el-scrollbar__wrap) {
      overflow-x: hidden;
    }

    :deep(.app-sidebar__nav) {
      display: flex;
      height: 100%;
      min-height: calc(
        var(--sidebar-nav-count) * var(--sidebar-nav-item-min-height) +
          (var(--sidebar-nav-count) - 1) * var(--sidebar-nav-gap) +
          var(--sidebar-nav-padding) * 2
      );
      flex-direction: column;
      gap: var(--sidebar-nav-gap);
      padding: var(--sidebar-nav-padding) 12px;
    }
  }

  .app-sidebar-nav-theme-slot {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    margin-left: auto;
    opacity: 0;
    transform: translateX(4px) scale(0.9);
    transition:
      opacity 0.18s ease,
      transform 0.18s ease;
  }

  &__nav-item:hover .app-sidebar-nav-theme-slot {
    opacity: 0.72;
    transform: translateX(0) scale(0.96);
  }

  &__nav-item--active .app-sidebar-nav-theme-slot {
    opacity: 1;
    transform: translateX(0) scale(1);
  }

  .app-sidebar-footer {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 14px 8px;
    border-top: 1px solid var(--color-line);
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    white-space: nowrap;
  }

  &__nav-item {
    position: relative;
    display: flex;
    flex: 0 1 var(--sidebar-nav-item-max-height);
    min-height: var(--sidebar-nav-item-min-height);
    max-height: var(--sidebar-nav-item-max-height);
    align-items: center;
    gap: 10px;
    padding: 0 14px;
    border: 0;
    border-radius: 8px;
    background: transparent;
    color: var(--color-text-muted);
    cursor: pointer;
    text-align: center;
    transition:
      transform 0.18s ease,
      background-color 0.18s ease,
      color 0.18s ease;
  }

  &__nav-item:hover {
    background: var(--color-panel-soft);
    transform: translateX(2px);
  }

  &__nav-item--active {
    background: var(--color-primary-soft);
    color: var(--color-primary);
  }

  &__nav-item--active::before {
    content: "";
    position: absolute;
    left: -4px;
    top: 9px;
    bottom: 9px;
    width: 3px;
    border-radius: 999px;
    background: var(--color-primary-solid);
  }

  &__nav-icon {
    display: grid;
    width: 20px;
    height: 20px;
    flex: 0 0 20px;
    color: currentColor;
    place-items: center;

    :deep(svg) {
      display: block;
    }
  }

  &__nav-label {
    display: inline-flex;
    height: 20px;
    align-items: center;
    // 全局字体栈以拉丁字体 Bahnschrift 打头，中文回退字形与其基线度量不一致，
    // 0.8 缩放下文字墨迹会整体偏高约 2px；显式指定中文字体使文字与图标居中对齐。
    font-family:
      "Microsoft YaHei UI", "Microsoft YaHei", "PingFang SC", "Noto Sans SC",
      sans-serif;
    font-size: var(--font-size-base);
    line-height: 1;
    padding-top: 1px;
    white-space: nowrap;
  }
}
</style>
