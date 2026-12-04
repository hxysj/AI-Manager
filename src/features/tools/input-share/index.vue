<template>
  <section class="input-share" aria-label="键鼠共享">
    <p v-if="!status && !failure" role="status">正在读取设备状态…</p>
    <p v-else-if="status?.supported === false">键鼠共享适用于 Windows。</p>
    <template v-else-if="status && layout">
      <section
        class="share-panel matrix-panel"
        aria-labelledby="matrix-heading"
      >
        <header class="panel-heading matrix-heading">
          <span class="heading-icon"
            ><Monitor :size="23" aria-hidden="true"
          /></span>
          <div class="heading-copy">
            <h2 id="matrix-heading">
              设备布局 <small>/ Computer Matrix</small>
            </h2>
            <p>拖动卡片匹配设备的摆放位置，从对应的屏幕边缘切换控制。</p>
          </div>
          <span class="drag-tip"
            ><Move :size="17" aria-hidden="true" />拖拽调整设备位置</span
          >
        </header>
        <div class="device-matrix" :data-two-rows="layout.twoRows">
          <div
            v-for="(slot, index) in slots"
            :key="index"
            :data-matrix-slot="index"
            :data-drop="dropSlot === index && drag?.index !== index"
            class="matrix-slot"
          >
            <button
              v-if="slot"
              class="device-card"
              :data-tone="
                slot.local ? 'local' : slot.online ? 'online' : 'offline'
              "
              :data-active="
                slot.local
                  ? status.mode !== 'controlling'
                  : status.mode === 'controlling' && slot.id === status.peerId
              "
              :data-selected="slot.id === currentPeerId"
              :data-dragging="drag?.index === index && drag.moved"
              type="button"
              :aria-label="`${slot.name}，${cardBadge(slot)}，位置 ${index + 1}`"
              :title="`${slot.name} · 拖拽或按 Alt + 方向键移动`"
              @click="selectPeer(slot.id)"
              @pointerdown="beginDrag($event, index)"
              @pointermove="moveDrag"
              @pointerup="endDrag"
              @pointercancel="cancelDrag"
              @lostpointercapture="cancelDrag"
              @keydown="moveWithKeys($event, index)"
            >
              <span class="device-badge"
                ><Monitor :size="13" aria-hidden="true" />{{
                  cardBadge(slot)
                }}</span
              >
              <span class="device-monitor" aria-hidden="true"
                ><span class="monitor-screen"
              /></span>
              <span class="device-name">{{ slot.name }}</span>
              <Grip :size="18" class="device-grip" aria-hidden="true" />
            </button>
            <div
              v-else
              class="empty-slot"
              :aria-label="`位置 ${index + 1} 空位`"
            >
              <Monitor :size="38" aria-hidden="true" />
              <span>空位</span>
              <Grip :size="18" aria-hidden="true" />
            </div>
            <span
              v-if="slot?.local && targetEdge"
              class="device-direction"
              :data-edge="targetEdge"
              aria-hidden="true"
              ><component
                :is="
                  targetEdge === 'top' || targetEdge === 'bottom'
                    ? ArrowUpDown
                    : ArrowLeftRight
                "
                :size="20"
            /></span>
          </div>
        </div>
        <div class="matrix-footer">
          <el-checkbox
            :model-value="layout.twoRows"
            :disabled="savingLayout || !status.running"
            @change="changeRows"
            >两行布局</el-checkbox
          >
          <span v-if="savingLayout" role="status">正在保存…</span>
          <span v-else-if="selectedPeer && !targetEdge" role="status"
            >将两台设备放在同一行或同一列即可切换</span
          >
        </div>
      </section>

      <section
        v-if="
          showPairing || status.pairingRequests?.length || pendingPeers.length
        "
        class="share-panel pairing-panel"
        aria-labelledby="pairing-heading"
      >
        <header class="panel-heading">
          <Link2 :size="22" class="panel-icon" aria-hidden="true" />
          <h2 id="pairing-heading">设备配对</h2>
        </header>
        <div class="pair-address">
          <span>本机配对地址</span>
          <code>{{ status.address || "等待局域网地址" }}</code>
        </div>
        <form class="pair-form" @submit.prevent="pairDevice">
          <label for="input-peer-address">对方地址</label>
          <input
            id="input-peer-address"
            v-model.trim="pairAddress"
            placeholder="输入对方页面显示的地址和端口"
            spellcheck="false"
          />
          <el-button
            type="primary"
            native-type="submit"
            :disabled="!pairAddress || Boolean(busy)"
            :loading="busy === 'pair'"
            >发起配对</el-button
          >
        </form>
        <div
          v-for="peer in pendingPeers"
          :key="peer.id"
          class="pair-request"
          role="status"
        >
          <span>{{ peer.name }} · 等待对方确认</span>
          <code>{{ peer.pairingCode }}</code>
        </div>
        <div
          v-for="request in status.pairingRequests"
          :key="request.id"
          class="pair-request"
        >
          <span>{{ request.name }} 请求配对。请核对两台电脑显示的配对码。</span>
          <code>{{ request.code }}</code>
          <el-button
            size="small"
            :disabled="Boolean(busy)"
            @click="respondPairing(request.id, false)"
            >拒绝</el-button
          >
          <el-button
            size="small"
            type="primary"
            :disabled="Boolean(busy)"
            @click="respondPairing(request.id, true)"
            >确认配对</el-button
          >
        </div>
      </section>

      <div class="share-details">
        <section
          class="share-panel connection-panel"
          aria-labelledby="connection-heading"
        >
          <header class="panel-heading">
            <Link2 :size="24" class="panel-icon" aria-hidden="true" />
            <h2 id="connection-heading">连接状态与权限</h2>
            <el-button
              class="pair-toggle"
              size="small"
              @click="showPairing = !showPairing"
              >配对设备</el-button
            >
          </header>
          <div class="connection-state" :data-ready="ready" role="status">
            <CircleCheck :size="22" aria-hidden="true" />
            <div>
              <span class="state-title">{{ stateText }}</span
              ><span v-if="stateDetail" class="state-detail">{{
                stateDetail
              }}</span>
            </div>
          </div>
          <div v-if="!pairedPeers.length" class="pairing-empty">
            <p>在两台电脑上打开键鼠共享，输入对方的配对地址。</p>
          </div>
          <div v-else class="connection-items">
            <div class="connection-row peer-row">
              <span class="row-label"
                ><Monitor :size="16" aria-hidden="true" />配对设备</span
              >
              <el-select
                :model-value="currentPeerId"
                :disabled="Boolean(busy || status.peerId || savingLayout)"
                aria-label="配对设备"
                @change="selectPeer"
              >
                <el-option
                  v-for="peer in pairedPeers"
                  :key="peer.id"
                  :label="peer.name"
                  :value="peer.id"
                />
              </el-select>
              <span
                v-if="selectedPeer"
                class="peer-status"
                :data-online="selectedPeer.online"
                ><i />{{ selectedPeer.online ? "在线" : "离线" }}</span
              >
            </div>
            <div class="connection-row permission-row">
              <span class="row-label"
                ><ShieldCheck :size="17" aria-hidden="true" />共享权限</span
              >
              <el-checkbox
                v-model="clipboard"
                :disabled="Boolean(busy || status.peerId)"
                >同步剪贴板文本</el-checkbox
              >
              <el-checkbox
                v-model="remember"
                :disabled="Boolean(busy || status.peerId)"
                >自动连接</el-checkbox
              >
            </div>
            <div class="connection-actions">
              <el-button
                v-if="selectedPeer"
                :disabled="Boolean(busy || savingLayout)"
                @click="dispatch('unpair')"
                >解除配对</el-button
              >
              <el-button
                v-if="status.peerId || status.automatic"
                plain
                type="danger"
                :loading="busy === 'stop'"
                @click="dispatch('stop')"
                >结束共享</el-button
              >
              <template v-if="!status.peerId">
                <el-button
                  :disabled="!canConnect"
                  :loading="busy === 'allow'"
                  @click="dispatch('allow')"
                  >允许控制</el-button
                >
                <el-button
                  type="primary"
                  :disabled="!canConnect || !targetEdge"
                  :loading="busy === 'start'"
                  @click="dispatch('start')"
                >
                  {{
                    status.paused && status.automatic
                      ? "恢复连接"
                      : "连接并共享"
                  }}
                </el-button>
              </template>
            </div>
          </div>
        </section>

        <section class="share-panel help-panel" aria-labelledby="help-heading">
          <header class="panel-heading">
            <Lightbulb :size="24" class="panel-icon" aria-hidden="true" />
            <h2 id="help-heading">使用提示</h2>
          </header>
          <div class="help-row">
            <span class="heading-icon"
              ><Monitor :size="21" aria-hidden="true"
            /></span>
            <div>
              <h3>屏幕边缘切换</h3>
              <p>从本机对应方向推向屏幕边缘。从对端相反方向的边缘移回。</p>
            </div>
          </div>
          <div class="help-row">
            <span class="heading-icon"
              ><Keyboard :size="21" aria-hidden="true"
            /></span>
            <div>
              <h3>暂停共享</h3>
              <p>控制端按 <kbd>Ctrl + Alt + Esc</kbd>，即刻回到本机。</p>
            </div>
          </div>
        </section>
      </div>
    </template>
    <p v-if="failure || status?.error" class="feedback" role="alert">
      {{ failure || status.error }}
    </p>
    <p class="visually-hidden" aria-live="polite">{{ layoutNotice }}</p>
  </section>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref } from "vue"
import {
  ArrowLeftRight,
  ArrowUpDown,
  CircleCheck,
  Grip,
  Keyboard,
  Lightbulb,
  Link2,
  Monitor,
  Move,
  ShieldCheck
} from "lucide-vue-next"
import { ElButton, ElCheckbox, ElOption, ElSelect } from "element-plus"
import "element-plus/es/components/button/style/css"
import "element-plus/es/components/checkbox/style/css"
import "element-plus/es/components/select/style/css"
import { inputShareApi } from "@/api/modules/input-share"

const edgeLabels = {
  left: "左侧",
  right: "右侧",
  top: "上边缘",
  bottom: "下边缘"
}
const status = ref(null)
const layout = ref(null)
const peerId = ref("")
const clipboard = ref(false)
const remember = ref(true)
const busy = ref("")
const savingLayout = ref(false)
const failure = ref("")
const pairAddress = ref("")
const showPairing = ref(false)
const layoutNotice = ref("")
const drag = ref(null)
const dropSlot = ref(-1)
let timer
let refreshing = false
let closed = false
let ignoreClick = false

const currentPeerId = computed(() => status.value?.peerId || peerId.value)
const pairedPeers = computed(
  () => status.value?.peers?.filter((peer) => peer.paired) || []
)
const pendingPeers = computed(
  () => status.value?.peers?.filter((peer) => peer.pairingCode) || []
)
const selectedPeer = computed(() =>
  pairedPeers.value.find((peer) => peer.id === currentPeerId.value)
)
const slots = computed(() =>
  layout.value.slots.map((id) => {
    if (id === "local")
      return { id, name: status.value.localName || "本机", local: true }
    return pairedPeers.value.find((peer) => peer.id === id)
  })
)
const ready = computed(() =>
  ["ready", "connected", "controlling", "receiving"].includes(
    status.value?.mode
  )
)
const targetEdge = computed(() => {
  if (!layout.value || !currentPeerId.value) return null
  const { slots, twoRows } = layout.value
  const local = slots.indexOf("local")
  const peer = slots.indexOf(currentPeerId.value)
  if (local < 0 || peer < 0) return null
  const columns = twoRows ? 2 : 4
  if (Math.floor(local / columns) === Math.floor(peer / columns))
    return peer < local ? "left" : "right"
  if (local % columns === peer % columns) return peer < local ? "top" : "bottom"
  return null
})
const canConnect = computed(() =>
  Boolean(
    selectedPeer.value &&
    (remember.value || selectedPeer.value.online) &&
    !busy.value &&
    !savingLayout.value
  )
)
const stateText = computed(() => {
  const state = status.value
  if (ready.value) return "已连接"
  if (state.paused && state.automatic) return "自动连接已暂停"
  if (state.mode === "allowed") return "等待对方连接"
  if (state.mode === "connecting" || state.automatic?.role === "source")
    return "正在连接对端"
  if (state.automatic?.role === "receiver") return "已授权 · 等待对端连接"
  return "等待连接"
})
const stateDetail = computed(() => {
  const { mode, expiresIn, edge } = status.value
  if (mode === "controlling") return "正在控制对端"
  if (mode === "receiving") return "对端正在控制本机"
  if (mode === "connected") return "等待对端切入"
  if (mode === "allowed") return `剩余 ${expiresIn} 秒`
  if (mode === "ready")
    return edge ? `从本机${edgeLabels[edge]}切换` : "等待布局对齐"
  return ""
})

function cardBadge(device) {
  if (device.local)
    return status.value.mode === "receiving" ? "正在接收键鼠" : "本机"
  if (device.id === currentPeerId.value && status.value.mode === "controlling")
    return "正在接收键鼠"
  return device.online ? "在线设备" : "离线设备"
}

// 从旧偏好恢复初始位置，已有布局直接按保存的四个槽位显示。
function initialLayout(state) {
  const edge = state.edge || state.automatic?.edge || "right"
  const twoRows = edge === "top" || edge === "bottom"
  const local = edge === "left" ? 1 : edge === "top" ? 2 : 0
  const target =
    edge === "top" || edge === "left" ? 0 : edge === "bottom" ? 2 : 1
  const slots = ["", "", "", ""]
  slots[local] = "local"
  slots[target] = peerId.value
  for (const peer of pairedPeers.value) {
    if (slots.includes(peer.id)) continue
    const free = slots.indexOf("")
    if (free < 0) break
    slots[free] = peer.id
  }
  return { slots, twoRows }
}

// 本页与独立窗口共用设备状态，拖拽期间保留用户正在调整的布局。
async function refresh() {
  if (refreshing || closed) return
  refreshing = true
  const previousLayout = layout.value
  const readLayout = !savingLayout.value
  try {
    const { data } = await inputShareApi({ action: "status" })
    if (closed) return
    const first = !status.value
    status.value = data
    if (!data.supported) return
    if (first) showPairing.value = !pairedPeers.value.length
    if (first && data.automatic) {
      peerId.value = data.automatic.peerId
      clipboard.value = data.automatic.clipboard
    }
    if (!pairedPeers.value.some((peer) => peer.id === peerId.value)) {
      peerId.value =
        pairedPeers.value.find((peer) => peer.online)?.id ||
        pairedPeers.value[0]?.id ||
        ""
    }
    if (
      !layout.value ||
      (readLayout &&
        layout.value === previousLayout &&
        !savingLayout.value &&
        !drag.value)
    ) {
      layout.value = data.layout || initialLayout(data)
    }
  } catch (error) {
    failure.value = String(error?.message || error)
  } finally {
    refreshing = false
  }
}

defineExpose({ refresh })

async function saveLayout(nextLayout) {
  if (savingLayout.value) return false
  const previous = layout.value
  savingLayout.value = true
  layout.value = nextLayout
  failure.value = ""
  try {
    await inputShareApi({ action: "save-layout", layout: nextLayout })
    status.value.layout = nextLayout
    return true
  } catch (error) {
    layout.value = previous
    failure.value = String(error?.message || error)
    return false
  } finally {
    savingLayout.value = false
  }
}

function changeRows(twoRows) {
  void saveLayout({ ...layout.value, twoRows })
}

async function selectPeer(id) {
  if (
    ignoreClick ||
    id === "local" ||
    status.value.peerId ||
    savingLayout.value
  )
    return
  const { slots } = layout.value
  if (!slots.includes(id)) {
    const open = slots.indexOf("")
    const index = open >= 0 ? open : slots.indexOf(peerId.value)
    const next = [...slots]
    next[index >= 0 ? index : slots.findIndex((slot) => slot !== "local")] = id
    if (!(await saveLayout({ ...layout.value, slots: next }))) return
  }
  peerId.value = id
}

async function swapSlots(from, to, restoreFocus = false) {
  if (from === to || to < 0 || to > 3 || savingLayout.value) return
  const next = [...layout.value.slots]
  const device = slots.value[from]
  if (!device) return
  const previous = next[to]
  next[to] = next[from]
  next[from] = previous
  if (await saveLayout({ ...layout.value, slots: next })) {
    layoutNotice.value = `${device.name}已移到位置 ${to + 1}`
    if (restoreFocus) {
      await nextTick()
      document.querySelector(`[data-matrix-slot="${to}"] .device-card`)?.focus()
    }
  }
}

// 指针捕获用于 WebView 内拖拽，释放时用命中的槽位交换卡片。
function beginDrag(event, index) {
  if (event.button !== 0 || !status.value.running || savingLayout.value) return
  ignoreClick = false
  drag.value = { index, x: event.clientX, y: event.clientY, moved: false }
  event.currentTarget.setPointerCapture(event.pointerId)
}

function moveDrag(event) {
  if (!drag.value) return
  if (
    !drag.value.moved &&
    Math.hypot(event.clientX - drag.value.x, event.clientY - drag.value.y) < 5
  )
    return
  drag.value.moved = true
  const slot = document
    .elementFromPoint(event.clientX, event.clientY)
    ?.closest("[data-matrix-slot]")
  dropSlot.value = slot ? Number(slot.dataset.matrixSlot) : -1
}

function endDrag(event) {
  if (!drag.value) return
  moveDrag(event)
  if (drag.value.moved) {
    ignoreClick = true
    void swapSlots(drag.value.index, dropSlot.value)
    setTimeout(() => {
      ignoreClick = false
    }, 0)
  }
  cancelDrag()
}

function cancelDrag() {
  drag.value = null
  dropSlot.value = -1
}

function moveWithKeys(event, index) {
  if (!event.altKey || !status.value.running) return
  const { twoRows } = layout.value
  const neighbors = {
    ArrowLeft: twoRows && index % 2 === 0 ? -1 : index - 1,
    ArrowRight: twoRows && index % 2 === 1 ? -1 : index + 1,
    ArrowUp: twoRows ? index - 2 : -1,
    ArrowDown: twoRows ? index + 2 : -1
  }
  const target = neighbors[event.key]
  if (target === undefined) return
  event.preventDefault()
  void swapSlots(index, target, true)
}

function pairDevice() {
  if (pairAddress.value) void dispatch("pair", { address: pairAddress.value })
}

function respondPairing(requestId, accept) {
  void dispatch("respond-pairing", { requestId, accept })
}

async function dispatch(action, details = {}) {
  if (busy.value) return
  busy.value = action
  failure.value = ""
  try {
    if (
      action === "start" &&
      !status.value.layout &&
      !(await saveLayout(layout.value))
    )
      return
    await inputShareApi({
      action,
      peerId: peerId.value,
      edge: targetEdge.value || "right",
      clipboard: clipboard.value,
      remember: remember.value,
      ...details
    })
    if (action === "pair") pairAddress.value = ""
  } catch (error) {
    failure.value = String(error?.message || error)
  } finally {
    busy.value = ""
    await refresh()
  }
}

onMounted(() => {
  async function poll() {
    await refresh()
    if (!closed) timer = setTimeout(poll, status.value?.peerId ? 150 : 750)
  }
  void poll()
})
onBeforeUnmount(() => {
  closed = true
  clearTimeout(timer)
})
</script>

<style scoped lang="less">
.input-share {
  --matrix-blue: var(--el-color-primary);
  --matrix-blue-soft: var(--el-color-primary-light-9);
  --matrix-green: var(--el-color-success);
  --matrix-green-soft: var(--el-color-success-light-9);
  display: grid;
  align-content: start;
  gap: clamp(14px, 2vw, 24px);
  min-height: 0;
  overflow: auto;
  padding: 12px 2px 24px;
  color: var(--color-text);

  .share-panel {
    min-width: 0;
    padding: clamp(14px, 2.4vw, 28px);
    border: 1px solid var(--color-line);
    border-radius: 15px;
    background: var(--color-panel);
    box-shadow: 0 2px 5px color-mix(in srgb, var(--color-text) 5%, transparent);
  }

  .panel-heading {
    display: flex;
    align-items: center;
    gap: 12px;

    h2 {
      margin: 0;
      font-size: clamp(16px, 2vw, 22px);
      line-height: 1.3;
    }

    .panel-icon {
      flex: none;
      color: var(--matrix-blue);
    }

    .heading-copy {
      min-width: 0;
      flex: 1;

      small {
        color: var(--color-text-muted);
        font-size: 0.8em;
      }

      p {
        margin: 4px 0 0;
        color: var(--color-text-muted);
        font-size: 13px;
      }
    }

    .drag-tip {
      display: inline-flex;
      flex: none;
      align-items: center;
      gap: 7px;
      padding: 6px 10px;
      border: 1px solid var(--color-line);
      border-radius: 10px;
      background: var(--color-panel-soft);
      color: var(--color-text-muted);
      font-size: 12px;
    }
  }

  .heading-icon {
    display: grid;
    flex: 0 0 42px;
    width: 42px;
    height: 42px;
    place-items: center;
    border-radius: 11px;
    background: var(--matrix-blue-soft);
    color: var(--matrix-blue);
  }

  .pairing-panel {
    display: grid;
    gap: 10px;

    .pair-address,
    .pair-request,
    .pair-form {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 8px;
      font-size: 13px;
    }

    .pair-address,
    .pair-request {
      padding: 7px 10px;
      border-radius: 7px;
      background: var(--color-panel-soft);
    }

    .pair-form {
      input {
        flex: 1 1 180px;
        min-width: 0;
        padding: 6px 9px;
        border: 1px solid var(--color-line-strong);
        border-radius: 7px;
        background: var(--color-panel);
        color: var(--color-text);
        font: inherit;
      }
    }
  }

  .matrix-panel {
    .device-matrix {
      --matrix-gap: clamp(12px, 2.2vw, 32px);
      display: grid;
      grid-template-columns: repeat(4, minmax(0, 1fr));
      gap: var(--matrix-gap);
      max-width: 1180px;
      margin: clamp(20px, 3.2vw, 42px) auto 16px;

      &[data-two-rows="true"] {
        max-width: 570px;
        grid-template-columns: repeat(2, minmax(0, 1fr));
      }

      .matrix-slot {
        position: relative;
        min-width: 0;

        &[data-drop="true"] {
          .device-card,
          .empty-slot {
            outline: 2px dashed var(--matrix-blue);
            outline-offset: 3px;
          }
        }

        .device-card,
        .empty-slot {
          box-sizing: border-box;
          height: 100%;
          display: flex;
          align-items: center;
          justify-content: center;
          flex-direction: column;
          gap: 10px;
          width: 100%;
          min-height: clamp(144px, 17vw, 206px);
          border-radius: 13px;
          text-align: center;
        }

        .device-card {
          --device-color: var(--color-text-muted);
          --device-soft: var(--color-panel-soft);
          --monitor-pale: #8798b7;
          --monitor-mid: #4e6588;
          --monitor-deep: #293b58;
          position: relative;
          padding: 26px 8px 8px;
          border: 1px solid var(--device-color);
          background: var(--device-soft);
          color: var(--color-text);
          font: inherit;
          cursor: grab;
          touch-action: none;
          user-select: none;
          transition:
            box-shadow 0.16s ease,
            opacity 0.16s ease;

          &[data-tone="local"] {
            --device-color: var(--matrix-blue);
            --device-soft: var(--matrix-blue-soft);
            --monitor-pale: #74d8fa;
            --monitor-mid: #1b88f1;
            --monitor-deep: #073a92;
          }

          &[data-tone="online"] {
            --device-color: var(--matrix-green);
            --device-soft: var(--matrix-green-soft);
            --monitor-pale: #d6f6a4;
            --monitor-mid: #73c83a;
            --monitor-deep: #25662b;
          }

          &[data-active="true"],
          &[data-selected="true"] {
            box-shadow:
              inset 0 0 0 1px var(--device-color),
              0 4px 14px
                color-mix(in srgb, var(--device-color) 16%, transparent);
          }

          &[data-dragging="true"] {
            opacity: 0.45;
            cursor: grabbing;
          }

          .device-badge {
            position: absolute;
            z-index: 1;
            top: 9px;
            left: 10px;
            display: inline-flex;
            align-items: center;
            gap: 5px;
            max-width: calc(100% - 20px);
            padding: 3px 8px;
            border-radius: 20px;
            background: var(--device-color);
            color: #fff;
            font-size: 11px;
            white-space: nowrap;
          }

          .device-monitor {
            position: relative;
            display: block;
            width: min(72%, 154px);
            aspect-ratio: 1.88;
            margin: 4px auto 9px;
            padding: 3px;
            border-radius: 5px;
            background: linear-gradient(145deg, #333b48, #111820 70%);
            box-shadow: 0 4px 9px #14253640;

            &::before,
            &::after {
              position: absolute;
              left: 50%;
              display: block;
              content: "";
              transform: translateX(-50%);
            }

            &::before {
              bottom: -9px;
              width: 17%;
              height: 10px;
              background: linear-gradient(90deg, #a4afba, #f0f3f7 50%, #778695);
            }

            &::after {
              bottom: -12px;
              width: 34%;
              height: 4px;
              border-radius: 50% 50% 2px 2px;
              background: linear-gradient(#bdc9d2, #6e7985);
            }

            .monitor-screen {
              display: block;
              width: 100%;
              height: 100%;
              border-radius: 2px;
              background:
                repeating-radial-gradient(
                  ellipse at 95% 140%,
                  transparent 0 11%,
                  color-mix(in srgb, var(--monitor-pale) 68%, transparent) 11.5%,
                  var(--monitor-deep) 18%,
                  transparent 23%
                ),
                linear-gradient(
                  145deg,
                  var(--monitor-pale),
                  var(--monitor-mid) 52%,
                  var(--monitor-deep)
                );
            }
          }

          .device-name {
            max-width: 100%;
            overflow: hidden;
            font-size: clamp(11px, 1.45vw, 16px);
            text-overflow: ellipsis;
            white-space: nowrap;
          }

          .device-grip {
            color: var(--device-color);
          }
        }

        .empty-slot {
          gap: 10px;
          border: 1px dashed var(--color-line-strong);
          background: color-mix(
            in srgb,
            var(--color-panel-soft) 57%,
            transparent
          );
          color: var(--color-text-muted);
          font-size: 13px;
        }

        .device-direction {
          position: absolute;
          z-index: 1;
          display: grid;
          place-items: center;
          color: var(--matrix-blue);
          pointer-events: none;

          &[data-edge="right"],
          &[data-edge="left"] {
            top: 50%;
            width: var(--matrix-gap);
            transform: translateY(-50%);
          }
          &[data-edge="right"] {
            left: 100%;
          }
          &[data-edge="left"] {
            right: 100%;
          }
          &[data-edge="top"],
          &[data-edge="bottom"] {
            left: 50%;
            height: var(--matrix-gap);
            transform: translateX(-50%);
          }
          &[data-edge="top"] {
            bottom: 100%;
          }
          &[data-edge="bottom"] {
            top: 100%;
          }
        }
      }
    }

    .matrix-footer {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 10px;
      color: var(--color-text-muted);
      font-size: 12px;

      :deep(.el-checkbox) {
        margin: 0;
        color: var(--color-text);
      }
    }
  }

  .share-details {
    display: grid;
    grid-template-columns: minmax(0, 1.22fr) minmax(0, 1fr);
    gap: inherit;

    .connection-panel {
      .panel-heading {
        flex-wrap: wrap;

        .pair-toggle {
          margin-inline-start: auto;
        }
      }

      .connection-state {
        display: flex;
        align-items: center;
        gap: 9px;
        min-height: 35px;
        margin: 14px 0 8px;
        color: var(--color-text-muted);

        &[data-ready="true"] {
          color: var(--matrix-green);
        }

        .state-title {
          font-size: 16px;
        }
        .state-detail {
          margin-left: 15px;
          color: var(--color-text-muted);
        }
      }

      .connection-items {
        display: grid;
        gap: 8px;
        padding-inline-start: 14px;
        border-inline-start: 1px solid var(--color-line);

        .connection-row {
          display: flex;
          flex-wrap: wrap;
          align-items: center;
          gap: 8px;
          min-height: 42px;
          padding: 4px 10px;
          border-radius: 8px;
          background: var(--color-panel-soft);

          .row-label {
            display: inline-flex;
            flex: 0 0 79px;
            align-items: center;
            gap: 5px;
            color: var(--color-text-muted);
            font-size: 12px;
          }

          :deep(.el-select) {
            flex: 1 1 120px;
          }
          :deep(.el-checkbox) {
            margin: 0;
          }

          .peer-status {
            display: inline-flex;
            align-items: center;
            gap: 5px;
            padding: 2px 9px;
            border-radius: 12px;
            color: var(--color-text-muted);

            &[data-online="true"] {
              background: var(--matrix-green-soft);
              color: var(--matrix-green);
            }
            i {
              width: 6px;
              height: 6px;
              border-radius: 50%;
              background: currentColor;
            }
          }
        }

        .connection-actions {
          display: flex;
          flex-wrap: wrap;
          gap: 8px;
          :deep(.el-button) {
            margin: 0;
          }
        }
      }
    }

    .help-panel {
      .help-row {
        display: flex;
        align-items: flex-start;
        gap: 12px;
        margin-top: 16px;
        padding-bottom: 12px;
        border-bottom: 1px solid var(--color-line);

        &:last-child {
          padding-bottom: 0;
          border-bottom: 0;
        }

        h3 {
          margin: 0;
          font-size: 15px;
        }
        p {
          margin: 4px 0 0;
          color: var(--color-text-muted);
          font-size: 13px;
        }
        kbd {
          padding: 2px 6px;
          border-radius: 6px;
          background: var(--matrix-blue-soft);
          color: var(--matrix-blue);
          font: inherit;
          white-space: nowrap;
        }
      }
    }
  }

  .feedback {
    margin: 0;
    color: var(--el-color-danger);
  }
  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
}

@media (max-width: 800px) {
  .input-share {
    .share-details {
      grid-template-columns: minmax(0, 1fr);
    }
    .panel-heading .drag-tip {
      display: none;
    }
    .matrix-panel
      .device-matrix
      .matrix-slot
      .device-card
      .device-badge
      .lucide {
      display: none;
    }
  }
}

@media (max-width: 470px) {
  .input-share .matrix-panel .device-matrix {
    --matrix-gap: 10px;
    .matrix-slot .device-card,
    .matrix-slot .empty-slot {
      min-height: 115px;
    }
    .matrix-slot .device-card .device-badge {
      left: 4px;
      max-width: calc(100% - 8px);
      padding-inline: 5px;
    }
  }
}
</style>
