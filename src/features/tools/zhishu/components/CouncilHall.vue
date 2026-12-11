<template>
  <section
    class="hall"
    :class="{ dense: seats.length >= 6 }"
    aria-label="议事圆桌"
  >
    <svg class="hall-bg-svg" viewBox="0 0 600 420" preserveAspectRatio="none">
      <defs>
        <pattern
          id="floorTile"
          width="48"
          height="48"
          patternUnits="userSpaceOnUse"
        >
          <path
            d="M48 0 H0 V48"
            fill="none"
            stroke="rgba(145,112,72,.08)"
            stroke-width="1"
          />
        </pattern>
      </defs>
      <rect width="600" height="420" fill="url(#floorTile)" />
      <circle cx="24" cy="24" r="7" fill="rgba(145,112,72,.14)" />
      <circle cx="576" cy="24" r="7" fill="rgba(145,112,72,.14)" />
      <circle cx="24" cy="396" r="7" fill="rgba(145,112,72,.14)" />
      <circle cx="576" cy="396" r="7" fill="rgba(145,112,72,.14)" />
    </svg>
    <div class="hall-floor">
      <div class="hall-stage">
        <svg class="stage-ring-svg" viewBox="0 0 100 100" aria-hidden="true">
          <circle
            cx="50"
            cy="50"
            :r="seats.length >= 7 ? 38.5 : 37.5"
            fill="none"
            stroke="rgba(146,112,70,.24)"
            stroke-width=".55"
            stroke-dasharray="2.2 2.2"
          />
          <circle
            cx="50"
            cy="50"
            r="29"
            fill="none"
            stroke="rgba(146,112,70,.14)"
            stroke-width=".5"
          />
        </svg>
        <div class="table-wrap">
          <svg viewBox="0 0 240 240" aria-hidden="true">
            <use :href="`${illustrations}#round-table`" />
          </svg>
          <div class="table-scroll-topic" :title="topic">
            {{ topic || "待提交议题" }}
          </div>
        </div>
        <div
          v-for="(seat, index) in seats"
          :key="seat.id"
          class="official"
          :class="{ selected: activeSeat === seat.id, speaking: seat.speaking }"
          :style="seatPosition(index)"
          :title="`${seat.name} · ${seat.model} · ${seat.activity} · ${seat.status}`"
          @click="selectSeat(seat, $event.currentTarget)"
          @focusin="selectSeat(seat, $event.currentTarget)"
          @focusout="closeSettingsOnBlur"
          @keydown.esc.stop="settingsAnchor = null"
        >
          <button
            class="official-seat"
            type="button"
            :aria-label="`查看 ${seat.name} 职责，${seat.activity}`"
            :aria-pressed="activeSeat === seat.id"
            :aria-haspopup="
              canConfigureProvider(seat.provider) ? 'dialog' : undefined
            "
            :aria-expanded="
              canConfigureProvider(seat.provider)
                ? Boolean(settingsSeat?.id === seat.id && settingsAnchor)
                : undefined
            "
            @keydown.tab="!canSwitchModel && focusSettings($event)"
          >
            <span class="official-portrait">
              <CouncilCostume :role="seat.role" />
            </span>
            <span
              v-if="seat.speaking"
              class="official-bubble"
              :class="{ 'bubble-left': index > seats.length / 2 }"
              aria-hidden="true"
            >
              <i v-for="dot in 3" :key="dot" class="bubble-dot" />
            </span>
          </button>
          <span class="official-label">
            <span>{{ seat.name.split("（")[0] }}</span>
            <select
              class="official-model"
              :aria-label="`切换 ${seat.name} 的模型`"
              :title="`切换模型 · ${seat.model}`"
              :value="seat.provider"
              :disabled="!canSwitchModel"
              @keydown.tab="focusSettings"
              @change="$emit('change-model', seat.role, $event.target.value)"
            >
              <option
                v-if="!readyModels.some((model) => model.id === seat.provider)"
                :value="seat.provider"
              >
                {{ seat.model }}
              </option>
              <option
                v-for="model in readyModels"
                :key="model.id"
                :value="model.id"
              >
                {{ model.name }}
              </option>
            </select>
            <span
              class="official-activity"
              :class="{ active: seat.speaking }"
              >{{ seat.activity }}</span
            >
          </span>
        </div>
      </div>
    </div>
    <ElPopover
      v-if="settingsSeat && settingsAnchor"
      :visible="true"
      virtual-triggering
      :virtual-ref="settingsAnchor"
      :append-to="settingsAnchor.closest('.zhishu-workspace') || undefined"
      placement="right"
      :width="settingsSeat.provider === 'qianwen' ? 300 : 184"
      popper-class="zhishu-deepseek-seat-settings"
      role="dialog"
      :title="
        settingsSeat.provider === 'doubao'
          ? '豆包设置'
          : settingsSeat.provider === 'qianwen'
            ? '千问设置'
            : 'DeepSeek 设置'
      "
    >
      <div
        ref="settingsPanel"
        v-click-outside:[settingsAnchor]="closeSettings"
        class="seat-settings-controls"
        @focusin.stop
        @focusout="closeSettingsOnBlur"
        @keydown.esc.stop="closeSettings(true)"
      >
        <slot
          :name="
            settingsSeat.provider === 'doubao'
              ? 'doubao-settings'
              : settingsSeat.provider === 'qianwen'
                ? 'qianwen-settings'
                : 'deepseek-settings'
          "
          :role="settingsSeat.id"
        />
      </div>
    </ElPopover>
    <p v-if="!seats.length" class="hall-empty">选择官员组合后查看席位</p>
  </section>
</template>

<script setup>
import { computed, ref, watch } from "vue"
import { ClickOutside as vClickOutside, ElPopover } from "element-plus"
import "element-plus/es/components/popover/style/css"
import CouncilCostume from "./CouncilCostume.vue"
import illustrations from "@/assets/zhishu/council-art.svg"

const props = defineProps({
  seats: { type: Array, required: true },
  activeSeat: { type: String, default: "" },
  topic: { type: String, default: "" },
  readyModels: { type: Array, required: true },
  canSwitchModel: Boolean,
  canConfigureDeepSeek: Boolean,
  canConfigureDoubao: Boolean,
  canConfigureQianwen: Boolean
})

const emit = defineEmits(["select", "change-model"])

const settingsAnchor = ref(null)
const settingsPanel = ref(null)
function canConfigureProvider(provider) {
  return (
    (provider === "deepseek" && props.canConfigureDeepSeek) ||
    (provider === "doubao" && props.canConfigureDoubao) ||
    (provider === "qianwen" && props.canConfigureQianwen)
  )
}

const settingsSeat = computed(() =>
  props.seats.find(
    (seat) =>
      seat.id === props.activeSeat && canConfigureProvider(seat.provider)
  )
)
watch(settingsSeat, (seat) => {
  if (!seat) settingsAnchor.value = null
})

function selectSeat(seat, element) {
  emit("select", seat.id)
  settingsAnchor.value = canConfigureProvider(seat.provider) ? element : null
}

function focusSettings(event) {
  if (event.shiftKey) return
  const control = settingsPanel.value?.querySelector("button:not(:disabled)")
  if (!control || !settingsAnchor.value?.contains(event.currentTarget)) return
  event.preventDefault()
  control.focus()
}

function closeSettingsOnBlur(event) {
  // 焦点在席位与浮层之间移动时继续显示设置。
  const next = event.relatedTarget
  if (
    next &&
    !settingsAnchor.value?.contains(next) &&
    !settingsPanel.value?.contains(next)
  )
    closeSettings()
}

function closeSettings(restoreFocus) {
  // Esc 返回原席位，离开浮层时保留用户当前焦点。
  if (restoreFocus === true)
    settingsAnchor.value?.querySelector(".official-seat")?.focus()
  settingsAnchor.value = null
}

// 从正上方开始按角度均分席位。
function seatPosition(index) {
  const angle = -Math.PI / 2 + (index * 2 * Math.PI) / props.seats.length
  const radius = props.seats.length >= 7 ? 38.5 : 37.5
  return {
    left: `calc(50% + var(--seat-radius-x, ${radius}%) * ${Math.cos(angle)})`,
    top: `calc(50% + var(--seat-radius-y, 31.5%) * ${Math.sin(angle)})`
  }
}
</script>

<style scoped lang="less">
.hall {
  min-height: 250px;
  flex: 1;
  border: 1px solid #d7c7ae;
  border-radius: 13px;
  position: relative;
  overflow: hidden;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 8px;
  background: radial-gradient(
    ellipse at 50% 50%,
    #fbf7ef 0%,
    #f3eadc 58%,
    #e6d8c3 100%
  );
  box-shadow:
    inset 0 0 0 5px rgba(255, 255, 255, 0.45),
    inset 0 0 50px rgba(95, 66, 36, 0.12),
    var(--shadow-sm);
}
.hall-bg-svg {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  pointer-events: none;
  z-index: 0;
}
.hall-stage {
  position: relative;
  width: 360px;
  height: 360px;
  z-index: 2;
  flex-shrink: 0;
}
.stage-ring-svg {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  pointer-events: none;
  z-index: 1;
}
.table-wrap {
  position: absolute;
  width: 48%;
  height: 48%;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%);
  z-index: 3;
  pointer-events: none;
}
.table-wrap svg {
  width: 100%;
  height: 100%;
  display: block;
  overflow: visible;
}
.table-scroll-topic {
  position: absolute;
  left: 50%;
  top: 49%;
  transform: translate(-50%, -50%);
  width: 52%;
  text-align: center;
  font-size: 15px;
  color: #4a3019;
  line-height: 1.3;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  overflow-wrap: anywhere;
  letter-spacing: 0.02em;
}

/* Officials arranged on true circle */
.official {
  position: absolute;
  z-index: 5;
  width: 88px;
  text-align: center;
  cursor: pointer;
  pointer-events: none;
  transform: translate(-50%, -50%);
  transition:
    left 0.45s cubic-bezier(0.22, 0.8, 0.28, 1),
    top 0.45s cubic-bezier(0.22, 0.8, 0.28, 1);
}
.hall.dense .official {
  width: 78px;
  --seat-radius-y: 37%;
  --bubble-offset: -20px;
}
.official-portrait {
  width: 58px;
  height: 64px;
  margin: 0 auto;
  position: relative;
  border-radius: 26px 26px 10px 10px;
  background: radial-gradient(circle at 50% 34%, #fffdf8 0%, #f5ebda 100%);
  border: 2px solid #d7be94;
  box-shadow:
    0 5px 12px rgba(60, 40, 18, 0.18),
    inset 0 1px 0 rgba(255, 255, 255, 0.9);
  overflow: hidden;
  transition:
    transform 0.2s ease,
    border-color 0.2s ease,
    box-shadow 0.2s ease;
}
.hall.dense .official-portrait,
.hall.compact .official-portrait {
  width: 44px;
  height: 48px;
}
.official-portrait svg {
  width: 100%;
  height: 100%;
  display: block;
}
.official:hover .official-portrait {
  transform: translateY(-3px) scale(1.04);
  border-color: #b98945;
}
.official.selected .official-portrait {
  border-color: var(--blue);
  box-shadow:
    0 0 0 3px rgba(57, 120, 216, 0.24),
    0 6px 14px rgba(34, 64, 120, 0.22);
  transform: translateY(-2px);
}
.official.speaking .official-portrait {
  border-color: #d99a26;
  animation: speakPulse 1.4s infinite ease-in-out;
}
@keyframes speakPulse {
  0%,
  100% {
    box-shadow:
      0 0 0 3px rgba(217, 154, 38, 0.28),
      0 6px 14px rgba(145, 95, 20, 0.22);
  }
  50% {
    box-shadow:
      0 0 0 7px rgba(217, 154, 38, 0.45),
      0 8px 18px rgba(145, 95, 20, 0.3);
  }
}
.official-label {
  display: inline-flex;
  flex-direction: column;
  align-items: center;
  gap: 0;
  margin-top: -9px;
  position: relative;
  z-index: 2;
  background: rgba(255, 253, 249, 0.96);
  border: 1px solid #d9c7aa;
  border-radius: 7px;
  padding: 2px 6px;
  box-shadow: 0 2px 6px rgba(52, 36, 18, 0.12);
  max-width: 100%;
}
.official.selected .official-label {
  border-color: var(--blue);
  background: #f3f8ff;
}
.official-label > span:first-child {
  font-size: 14px;
  line-height: 1.3;
  color: #332415;
  white-space: nowrap;
}

.hall {
  .hall-floor {
    position: relative;
    width: 100%;
    height: 100%;
    display: grid;
    place-items: center;
    container-type: size;

    .hall-stage {
      width: clamp(230px, min(100cqw, 100cqh), 460px);
      height: auto;
      aspect-ratio: 1;

      .official {
        display: grid;
        justify-items: center;

        .official-seat {
          display: grid;
          position: relative;
          padding: 0;
          border: 0;
          border-radius: 26px 26px 10px 10px;
          background: transparent;
          cursor: pointer;
          pointer-events: auto;

          .official-bubble {
            position: absolute;
            z-index: 3;
            inset-block-start: 60%;
            inset-inline-start: calc(100% + var(--bubble-offset, -10px));
            display: flex;
            align-items: center;
            gap: 3px;
            padding: 5px;
            border: 1px solid #b6cbe8;
            border-radius: 9px;
            background: #fff;
            box-shadow: 0 2px 6px rgba(35, 66, 115, 0.14);
            color: #3978c2;
            pointer-events: none;
            transform: translateY(-30%);

            &::before {
              content: "";
              position: absolute;
              inset-block-start: 50%;
              inset-inline-start: -4px;
              width: 6px;
              height: 6px;
              border-inline-start: inherit;
              border-block-end: inherit;
              background: inherit;
              transform: translateY(-50%) rotate(45deg);
            }
            &.bubble-left {
              inset-inline-start: auto;
              inset-inline-end: calc(100% + var(--bubble-offset, -10px));

              &::before {
                inset-inline-start: auto;
                inset-inline-end: -4px;
                transform: translateY(-50%) rotate(225deg);
              }
            }
            .bubble-dot {
              width: 4px;
              height: 4px;
              border-radius: 50%;
              background: currentColor;
              animation: bubble-bounce 1.2s ease-in-out infinite;

              &:nth-child(2) {
                animation-delay: 150ms;
              }
              &:nth-child(3) {
                animation-delay: 300ms;
              }
              @media (prefers-reduced-motion: reduce) {
                animation: none;
              }
            }
          }
        }

        .official-label {
          pointer-events: auto;

          .official-model {
            min-width: 0;
            max-width: 100%;
            padding: 0 2px;
            border: 0;
            border-radius: 3px;
            appearance: none;
            background: transparent;
            color: #7a6852;
            font-size: 12px;
            line-height: 1.3;
            text-align: center;
            text-decoration: underline dotted;
            text-underline-offset: 2px;
            text-overflow: ellipsis;
            cursor: pointer;

            &:hover:not(:disabled) {
              color: var(--blue);
            }

            &:disabled {
              text-decoration: none;
              opacity: 1;
              cursor: default;
            }
          }

          .official-activity {
            padding: 1px 5px;
            border-radius: 8px;
            background: #f0f2f5;
            color: #525e6e;
            font-size: 11px;
            line-height: 1.2;
            white-space: nowrap;

            &.active {
              background: #e8f1ff;
              color: #2459a3;
            }
          }
        }
      }
    }
  }
  .hall-empty {
    position: absolute;
    bottom: 14px;
    margin: 0;
    color: #7a6852;
    font-size: 13px;
  }
}
@container (max-height: 328px) or (max-width: 328px) {
  .hall .hall-floor .hall-stage .official {
    width: 74px;
    --seat-radius-x: 43%;
    --seat-radius-y: 31%;

    .official-portrait {
      width: 38px;
      height: 41px;
    }
    .official-seat .official-bubble {
      gap: 2px;
      padding: 4px 3px;

      .bubble-dot {
        width: 3px;
        height: 3px;
      }
    }
    .official-label {
      gap: 0;
      padding: 1px 4px;

      > span:first-child {
        font-size: 12px;
        line-height: 1.2;
      }
      .official-model,
      .official-activity {
        font-size: 11px;
        line-height: 1.2;
      }
      .official-activity {
        padding-block: 0;
      }
    }
  }
  .hall.dense .hall-floor .hall-stage .official {
    --seat-radius-y: 36%;
    --bubble-offset: -15px;

    .official-portrait {
      width: 32px;
      height: 34px;
    }
    .official-label {
      > span:first-child {
        font-size: 11px;
      }
      .official-model,
      .official-activity {
        font-size: 10px;
      }
    }
  }
}
@keyframes bubble-bounce {
  0%,
  60%,
  100% {
    opacity: 0.45;
    transform: translateY(0);
  }
  30% {
    opacity: 1;
    transform: translateY(-2px);
  }
}
@media (prefers-reduced-motion: reduce) {
  .official,
  .official-portrait,
  .official.speaking .official-portrait {
    transition: none;
    animation: none;
  }
}
</style>
