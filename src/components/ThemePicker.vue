<template>
  <button
    ref="triggerRef"
    :class="[
      'theme-picker-trigger',
      buttonClass,
      { 'theme-picker-trigger-open': open }
    ]"
    type="button"
    :title="`当前主题：${currentOption.label}（点击切换）`"
    :aria-label="`当前主题：${currentOption.label}，打开主题选择`"
    :aria-expanded="open"
    aria-haspopup="menu"
    @click.stop="toggleMenu"
  >
    <ThemeSlot name="picker.trigger" :theme-id="themeMode">
      <Sun v-if="themeMode === 'light'" :size="17" :stroke-width="1.9" />
      <Moon v-else :size="17" :stroke-width="1.9" />
    </ThemeSlot>
  </button>

  <Teleport to="body">
    <div
      v-if="open"
      ref="popoverRef"
      class="theme-picker-popover"
      role="menu"
      aria-label="主题选择"
      :style="popoverStyle"
    >
      <div class="theme-picker-header">
        <span class="theme-picker-title">界面主题</span>
      </div>
      <div class="theme-picker-list">
        <button
          v-for="item in THEME_OPTIONS"
          :key="item.id"
          :class="[
            'theme-picker-option',
            { 'theme-picker-option-active': item.id === themeMode }
          ]"
          type="button"
          role="menuitemradio"
          :aria-checked="item.id === themeMode"
          @click="handleSelect(item.id)"
        >
          <span class="theme-picker-swatches" aria-hidden="true">
            <span
              v-for="(color, index) in item.swatches"
              :key="`${item.id}-${index}`"
              class="theme-picker-swatch"
              :style="{ background: color }"
            />
          </span>
          <span class="theme-picker-meta">
            <span class="theme-picker-name">{{ item.label }}</span>
            <span class="theme-picker-desc">{{ item.description }}</span>
            <ThemeSlot
              class="theme-picker-custom-preview"
              name="picker.preview"
              :theme-id="item.id"
            />
          </span>
          <Check
            v-if="item.id === themeMode"
            class="theme-picker-check"
            :size="15"
            :stroke-width="2.2"
          />
        </button>
      </div>
    </div>
  </Teleport>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, ref } from "vue"
import { Check, Moon, Sun } from "lucide-vue-next"
import { getThemeOption, THEME_OPTIONS } from "@/constants/themes"
import ThemeSlot from "@/components/ThemeSlot.vue"

const props = defineProps({
  themeMode: {
    type: String,
    default: "light"
  },
  buttonClass: {
    type: String,
    default: ""
  },
  placement: {
    type: String,
    default: "bottom-end"
  }
})

const emit = defineEmits(["select"])

const open = ref(false)
const triggerRef = ref(null)
const popoverRef = ref(null)
const popoverStyle = ref({})

const currentOption = computed(() => getThemeOption(props.themeMode))

function updatePosition() {
  const triggerEl = triggerRef.value
  if (!triggerEl) return

  const rect = triggerEl.getBoundingClientRect()
  const popoverWidth = 228
  const gap = 8
  const viewportPadding = 12
  let left =
    props.placement === "bottom-start" ? rect.left : rect.right - popoverWidth

  const maxLeft = window.innerWidth - popoverWidth - viewportPadding
  left = Math.max(viewportPadding, Math.min(left, maxLeft))

  const top = Math.min(rect.bottom + gap, window.innerHeight - 220)
  popoverStyle.value = {
    top: `${Math.max(viewportPadding, top)}px`,
    left: `${left}px`,
    width: `${popoverWidth}px`
  }
}

function closeMenu() {
  if (!open.value) return
  open.value = false
  window.removeEventListener("pointerdown", handleOutsidePointerDown, true)
  window.removeEventListener("keydown", handleKeydown)
  window.removeEventListener("resize", closeMenu)
  window.removeEventListener("scroll", closeMenu, true)
}

function handleOutsidePointerDown(event) {
  const target = event.target
  if (
    triggerRef.value?.contains(target) ||
    popoverRef.value?.contains(target)
  ) {
    return
  }
  closeMenu()
}

function handleKeydown(event) {
  if (event.key === "Escape") {
    closeMenu()
  }
}

function toggleMenu() {
  if (open.value) {
    closeMenu()
    return
  }

  open.value = true
  updatePosition()
  nextTick(updatePosition)
  window.addEventListener("pointerdown", handleOutsidePointerDown, true)
  window.addEventListener("keydown", handleKeydown)
  window.addEventListener("resize", closeMenu)
  window.addEventListener("scroll", closeMenu, true)
}

function handleSelect(themeId) {
  emit("select", themeId)
  closeMenu()
}

onBeforeUnmount(() => {
  closeMenu()
})
</script>

<style scoped lang="less">
.theme-picker-trigger {
  display: flex;
  align-items: center;
  justify-content: center;
}

.theme-picker-trigger-open {
  background: var(--color-primary-soft);
  color: var(--color-primary);
}
</style>

<style lang="less">
.theme-picker-popover {
  position: fixed;
  z-index: 2200;
  padding: 8px;
  border: 1px solid var(--color-line);
  border-radius: 12px;
  background: var(--color-panel);
  box-shadow: var(--shadow-panel);
  color: var(--color-text);

  .theme-picker-header {
    display: flex;
    align-items: center;
    padding: 4px 8px 6px;

    .theme-picker-title {
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
    }
  }

  .theme-picker-list {
    display: flex;
    flex-direction: column;
    gap: 4px;

    .theme-picker-option {
      display: flex;
      width: 100%;
      align-items: center;
      gap: 10px;
      padding: 8px 10px;
      border: 1px solid transparent;
      border-radius: 9px;
      background: transparent;
      color: var(--color-text);
      cursor: pointer;
      text-align: left;
      transition:
        background-color 0.16s ease,
        border-color 0.16s ease;

      &:hover {
        background: var(--color-panel-soft);
      }

      .theme-picker-swatches {
        display: flex;
        flex: none;
        align-items: center;

        .theme-picker-swatch {
          width: 12px;
          height: 12px;
          border: 1px solid var(--color-line-strong);
          border-radius: 999px;
          margin-left: -4px;

          &:first-child {
            margin-left: 0;
          }
        }
      }

      .theme-picker-meta {
        display: flex;
        min-width: 0;
        flex: 1;
        flex-direction: column;
        gap: 1px;

        .theme-picker-name {
          color: var(--color-text);
          font-size: var(--font-size-sm);
          line-height: 1.3;
        }

        .theme-picker-desc {
          color: var(--color-text-muted);
          font-size: var(--font-size-xs);
          line-height: 1.3;
        }

        .theme-picker-custom-preview {
          margin-top: 4px;
        }
      }

      .theme-picker-check {
        flex: none;
        color: var(--color-primary);
      }
    }

    .theme-picker-option-active {
      border-color: var(--color-info-line);
      background: var(--color-primary-soft);

      &:hover {
        background: var(--color-primary-soft);
      }
    }
  }
}
</style>
