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
        <span class="theme-picker-title" data-emphasis>界面主题</span>
        <span class="theme-picker-current">{{ currentOption.label }}</span>
      </div>
      <div class="theme-picker-groups">
        <section
          v-for="group in groupedThemes"
          :key="group.id"
          class="theme-picker-group"
        >
          <div class="theme-picker-group-label">{{ group.label }}</div>
          <div
            :class="[
              'theme-picker-list',
              group.id === 'basic'
                ? 'theme-picker-list-basic'
                : 'theme-picker-list-featured'
            ]"
          >
            <button
              v-for="item in group.items"
              :key="item.id"
              :class="[
                'theme-picker-option',
                {
                  'theme-picker-option-basic': group.id === 'basic',
                  'theme-picker-option-active': item.id === themeMode
                }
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
                <span class="theme-picker-name-row">
                  <span class="theme-picker-name" data-emphasis>{{
                    item.label
                  }}</span>
                  <span
                    v-if="group.id !== 'basic'"
                    class="theme-picker-mode-tag"
                  >
                    {{ item.baseMode === "dark" ? "暗色" : "浅色" }}
                  </span>
                </span>
                <span class="theme-picker-desc">{{ item.description }}</span>
                <ThemeSlot
                  class="theme-picker-custom-preview"
                  name="picker.preview"
                  :theme-id="item.id"
                />
              </span>
              <span
                v-if="item.id === themeMode"
                class="theme-picker-check"
                aria-hidden="true"
              >
                <Check :size="14" :stroke-width="2.4" />
              </span>
            </button>
          </div>
        </section>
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

const groupedThemes = computed(() => {
  const basic = THEME_OPTIONS.filter((item) => item.group === "basic")
  const featured = THEME_OPTIONS.filter((item) => item.group !== "basic")
  return [
    { id: "basic", label: "基础主题", items: basic },
    { id: "featured", label: "特色主题", items: featured }
  ].filter((group) => group.items.length > 0)
})

function updatePosition() {
  const triggerEl = triggerRef.value
  if (!triggerEl) return

  const rect = triggerEl.getBoundingClientRect()
  const popoverWidth = 336
  const gap = 8
  const viewportPadding = 12
  let left =
    props.placement === "bottom-start" ? rect.left : rect.right - popoverWidth

  const maxLeft = window.innerWidth - popoverWidth - viewportPadding
  left = Math.max(viewportPadding, Math.min(left, maxLeft))

  const popoverHeight = popoverRef.value?.offsetHeight || 480
  const maxTop = Math.max(
    viewportPadding,
    window.innerHeight - popoverHeight - viewportPadding
  )
  const top = Math.min(rect.bottom + gap, maxTop)
  popoverStyle.value = {
    top: `${Math.max(viewportPadding, top)}px`,
    left: `${left}px`,
    width: `${popoverWidth}px`
  }
}

function handleExternalScroll(event) {
  if (popoverRef.value?.contains(event.target)) {
    return
  }
  closeMenu()
}

function closeMenu() {
  if (!open.value) return
  open.value = false
  window.removeEventListener("pointerdown", handleOutsidePointerDown, true)
  window.removeEventListener("keydown", handleKeydown)
  window.removeEventListener("resize", closeMenu)
  window.removeEventListener("scroll", handleExternalScroll, true)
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
  window.addEventListener("scroll", handleExternalScroll, true)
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
  padding: 10px;
  border: 1px solid var(--color-line);
  border-radius: 14px;
  background: var(--color-panel);
  box-shadow: var(--shadow-panel);
  color: var(--color-text);

  .theme-picker-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 2px 6px 10px;
    margin-bottom: 8px;
    border-bottom: 1px solid var(--color-line);

    .theme-picker-title {
      color: var(--color-text);
      font-size: var(--font-size-sm);
    }

    .theme-picker-current {
      padding: 2px 8px;
      border-radius: 999px;
      background: var(--color-primary-soft);
      color: var(--color-primary);
      font-size: var(--font-size-xs);
      line-height: 1.3;
    }
  }

  .theme-picker-groups {
    display: flex;
    max-height: min(560px, calc(100vh - 56px));
    flex-direction: column;
    gap: 10px;
    overflow-y: auto;
    padding-right: 2px;
    scrollbar-width: thin;
    scrollbar-color: var(--color-line-strong) transparent;

    &::-webkit-scrollbar {
      width: 5px;
    }

    &::-webkit-scrollbar-track {
      background: transparent;
    }

    &::-webkit-scrollbar-thumb {
      border-radius: 999px;
      background: var(--color-line-strong);
    }

    .theme-picker-group {
      display: flex;
      flex-direction: column;
      gap: 6px;

      .theme-picker-group-label {
        padding: 0 4px;
        color: var(--color-text-soft);
        font-size: var(--font-size-xs);
        letter-spacing: 0.04em;
      }

      .theme-picker-list {
        display: flex;
        flex-direction: column;
        gap: 6px;

        .theme-picker-option {
          display: flex;
          width: 100%;
          align-items: center;
          gap: 10px;
          padding: 8px 10px;
          border: 1px solid var(--color-line);
          border-radius: 10px;
          background: var(--color-panel);
          color: var(--color-text);
          cursor: pointer;
          text-align: left;
          transition:
            background-color 0.16s ease,
            border-color 0.16s ease,
            transform 0.14s ease;

          &:hover {
            border-color: var(--color-line-strong);
            background: var(--color-panel-soft);
          }

          .theme-picker-swatches {
            display: flex;
            flex: none;
            align-items: center;
            padding: 4px 5px;
            border: 1px solid var(--color-line);
            border-radius: 8px;
            background: var(--color-panel-soft);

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
            align-items: flex-start;
            gap: 2px;

            .theme-picker-name-row {
              display: flex;
              max-width: 100%;
              align-items: center;
              gap: 6px;

              .theme-picker-name {
                color: var(--color-text);
                font-size: var(--font-size-sm);
                line-height: 1.3;
                white-space: nowrap;
              }

              .theme-picker-mode-tag {
                flex: none;
                padding: 1px 6px;
                border-radius: 999px;
                background: var(--color-panel-soft);
                color: var(--color-text-muted);
                font-size: 11px;
                line-height: 1.35;
              }
            }

            .theme-picker-desc {
              max-width: 100%;
              overflow: hidden;
              color: var(--color-text-muted);
              font-size: var(--font-size-xs);
              line-height: 1.3;
              text-overflow: ellipsis;
              white-space: nowrap;
            }

            .theme-picker-custom-preview {
              margin-top: 4px;
              justify-content: flex-start;
            }
          }

          .theme-picker-check {
            display: inline-flex;
            width: 20px;
            height: 20px;
            flex: none;
            align-items: center;
            justify-content: center;
            border-radius: 999px;
            background: var(--color-primary);
            color: #ffffff;
          }
        }

        .theme-picker-option-basic {
          align-items: center;
          padding: 8px 9px;
          gap: 8px;

          .theme-picker-swatches {
            padding: 3px 4px;
          }
        }

        .theme-picker-option-active {
          border-color: var(--color-primary);
          background: var(--color-primary-soft);

          &:hover {
            border-color: var(--color-primary);
            background: var(--color-primary-soft);
          }

          .theme-picker-meta {
            .theme-picker-name-row {
              .theme-picker-mode-tag {
                background: var(--color-panel);
                color: var(--color-primary);
              }
            }
          }
        }
      }

      .theme-picker-list-basic {
        display: grid;
        grid-template-columns: repeat(2, minmax(0, 1fr));
        gap: 6px;
      }
    }
  }
}
</style>
