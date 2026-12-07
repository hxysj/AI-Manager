<template>
  <section class="input-share" aria-label="键鼠共享" @scroll="closeDeviceMenu">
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
          <span v-if="!status.sharedLayout" class="drag-tip"
            ><Move :size="17" aria-hidden="true" />拖拽调整设备位置</span
          >
        </header>
        <div class="device-matrix" :data-two-rows="displayLayout.twoRows">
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
              :data-active="slot.id === controllingId"
              :data-dragging="drag?.index === index && drag.moved"
              type="button"
              :aria-label="`${slot.name}，${cardBadge(slot)}，位置 ${index + 1}`"
              :title="
                status.sharedLayout
                  ? slot.name
                  : `${slot.name} · 拖拽或按 Alt + 方向键移动`
              "
              @contextmenu="openDeviceMenu($event, slot.id)"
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
              v-for="edge in slot?.local ? hostEdges : []"
              :key="edge"
              class="device-direction"
              :data-edge="edge"
              aria-hidden="true"
              ><component
                :is="
                  edge === 'top' || edge === 'bottom'
                    ? ArrowUpDown
                    : ArrowLeftRight
                "
                :size="20"
            /></span>
          </div>
        </div>
        <div v-if="!status.sharedLayout" class="matrix-footer">
          <el-checkbox
            :model-value="layout.twoRows"
            :disabled="savingLayout || !status.running"
            @change="changeRows"
            >两行布局</el-checkbox
          >
          <span v-if="savingLayout" role="status">正在保存…</span>
          <span
            v-else-if="pairedPeers.length && !hostEdges.length"
            role="status"
            >把已配对设备放到本机同行或同列即可连接</span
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
              @click="pairFormDialog.showModal()"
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
            <p>在两台电脑上打开「配对设备」，输入对方的配对地址。</p>
          </div>
          <div v-else class="connection-items">
            <ul class="paired-device-list" aria-label="配对设备">
              <li
                v-for="peer in pairedPeers"
                :key="peer.id"
                class="paired-device-row"
                tabindex="0"
                @contextmenu="openDeviceMenu($event, peer.id)"
                @keydown.context-menu="openDeviceMenu($event, peer.id)"
                @keydown.shift.f10="openDeviceMenu($event, peer.id)"
              >
                <Monitor :size="16" aria-hidden="true" />
                <span class="paired-device-name">{{ peer.name }}</span>
                <span class="paired-device-status" :data-online="peer.online">
                  {{ peer.online ? "在线" : "离线" }}
                </span>
                <el-button
                  v-if="!status.sharedLayout && !layout.slots.includes(peer.id)"
                  size="small"
                  :disabled="
                    Boolean(busy || savingLayout || !layout.slots.includes(''))
                  "
                  :title="
                    layout.slots.includes('')
                      ? undefined
                      : '请先右键移出一台设备'
                  "
                  @click="addDeviceToLayout(peer.id)"
                  >放入布局</el-button
                >
              </li>
            </ul>
            <div class="connection-actions">
              <el-button
                v-if="
                  status.peerId ||
                  status.hosting ||
                  status.automatic?.role === 'source'
                "
                plain
                type="danger"
                :loading="busy === 'stop'"
                @click="dispatch('stop')"
                >结束共享</el-button
              >
              <template
                v-if="
                  !status.peerId &&
                  !status.hosting &&
                  (status.automatic?.role !== 'source' || status.paused)
                "
              >
                <el-button
                  type="primary"
                  :disabled="Boolean(busy || savingLayout || !hostEdges.length)"
                  :loading="busy === 'start'"
                  @click="dispatch('start')"
                >
                  {{
                    status.paused && status.automatic?.role === "source"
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
              <p>沿设备布局移动到屏幕边缘，切换到同方向的下一台设备。</p>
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
    <div
      v-if="deviceMenu"
      ref="deviceMenuPanel"
      class="device-menu"
      role="menu"
      :style="{ left: `${deviceMenu.x}px`, top: `${deviceMenu.y}px` }"
      @pointerdown.stop
      @keydown.esc.stop="closeDeviceMenu(true)"
      @keydown.up.down.prevent="focusMenuItem"
    >
      <button
        v-for="item in deviceMenuItems"
        :key="item.action"
        class="device-menu-item"
        :data-danger="item.action === 'unpair'"
        type="button"
        role="menuitem"
        :disabled="Boolean(busy || savingLayout)"
        @click="runDeviceMenuAction(item.action)"
      >
        {{ item.label }}
      </button>
    </div>
    <dialog
      ref="pairFormDialog"
      class="pairing-dialog"
      aria-labelledby="pair-form-title"
    >
      <form class="pairing-dialog-content" @submit.prevent="pairDevice">
        <h2 id="pair-form-title" class="pairing-dialog-title">设备配对</h2>
        <div class="pairing-dialog-code">
          <span>本机配对地址</span>
          <code class="pairing-address">{{
            status?.address || "等待局域网地址"
          }}</code>
        </div>
        <label class="pair-form-field" for="input-peer-address">
          对方地址
          <input
            id="input-peer-address"
            v-model.trim="pairAddress"
            placeholder="输入对方页面显示的地址和端口"
            spellcheck="false"
            autofocus
          />
        </label>
        <p class="pairing-dialog-description">
          配对成功后，两台设备互相允许键鼠控制。新复制的文本和图片会分发给当前已连接的设备。
        </p>
        <div
          v-for="peer in pendingPeers"
          :key="peer.id"
          class="pairing-dialog-code"
          role="status"
        >
          <span>{{ peer.name }} · 等待对方确认</span>
          <code>{{ peer.pairingCode }}</code>
        </div>
        <p
          v-if="pairFormFailure || status?.pairingError"
          class="feedback"
          role="alert"
        >
          {{ pairFormFailure || status.pairingError }}
        </p>
        <div class="pairing-dialog-actions">
          <el-button @click="pairFormDialog.close()">关闭</el-button>
          <el-button
            type="primary"
            native-type="submit"
            :disabled="!pairAddress || Boolean(busy)"
            :loading="busy === 'pair'"
            >发起配对</el-button
          >
        </div>
      </form>
    </dialog>
    <dialog
      ref="pairingDialog"
      class="pairing-dialog"
      aria-labelledby="pairing-request-title"
      aria-describedby="pairing-request-description"
      @cancel.prevent
    >
      <div v-if="pairingRequest" class="pairing-dialog-content">
        <h2
          id="pairing-request-title"
          ref="pairingTitle"
          class="pairing-dialog-title"
          tabindex="-1"
          autofocus
        >
          设备配对请求
        </h2>
        <p id="pairing-request-description" class="pairing-dialog-description">
          {{ pairingRequest.name }} 请求配对。请核对两台电脑上的配对码。
        </p>
        <div class="pairing-dialog-code">
          <span>配对码</span>
          <code>{{ pairingRequest.code }}</code>
        </div>
        <p class="pairing-dialog-description">
          确认配对后，两台设备互相允许键鼠控制。新复制的文本和图片会分发给当前已连接的设备。
        </p>
        <p v-if="pairingFailure" class="feedback" role="alert">
          {{ pairingFailure }}
        </p>
        <div class="pairing-dialog-actions">
          <el-button
            :disabled="Boolean(busy)"
            @click="respondPairing(pairingRequest.id, false)"
            >拒绝</el-button
          >
          <el-button
            type="primary"
            :disabled="Boolean(busy)"
            @click="respondPairing(pairingRequest.id, true)"
            >确认配对</el-button
          >
        </div>
      </div>
    </dialog>
    <p v-if="failure || status?.error" class="feedback" role="alert">
      {{ failure || status.error }}
    </p>
    <p class="visually-hidden" aria-live="polite">{{ layoutNotice }}</p>
  </section>
</template>

<script setup>
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue"
import {
  ArrowLeftRight,
  ArrowUpDown,
  CircleCheck,
  Grip,
  Keyboard,
  Lightbulb,
  Link2,
  Monitor,
  Move
} from "lucide-vue-next"
import { ElButton, ElCheckbox } from "element-plus"
import "element-plus/es/components/button/style/css"
import "element-plus/es/components/checkbox/style/css"
import { inputShareApi } from "@/api/modules/input-share"

const edgeLabels = {
  left: "左侧",
  right: "右侧",
  top: "上边缘",
  bottom: "下边缘"
}
const status = ref(null)
const layout = ref(null)
const busy = ref("")
const savingLayout = ref(false)
const failure = ref("")
const pairAddress = ref("")
const pairFormDialog = ref(null)
const pairFormFailure = ref("")
const pairingDialog = ref(null)
const pairingTitle = ref(null)
const pairingFailure = ref("")
const layoutNotice = ref("")
const deviceMenu = ref(null)
const deviceMenuPanel = ref(null)
const drag = ref(null)
const dropSlot = ref(-1)
let timer
let refreshing = false
let pairingRevision = 0
let closed = false

const receiverAuthorized = computed(() =>
  pairedPeers.value.some((peer) =>
    status.value?.receiverPeerIds?.includes(peer.id)
  )
)
const pairedPeers = computed(
  () => status.value?.peers?.filter((peer) => peer.paired) || []
)
const deviceMenuItems = computed(() => {
  const id = deviceMenu.value?.id
  if (!id) return []
  const items = []
  if (!status.value.sharedLayout && layout.value.slots.includes(id))
    items.push({ action: "remove-layout", label: "移出布局" })
  if (status.value.receiverPeerIds?.includes(id))
    items.push({ action: "revoke-receiver", label: "撤销接收权限" })
  else if (
    !status.value.peerId &&
    !status.value.hosting &&
    status.value.automatic?.role !== "source"
  )
    items.push({ action: "allow", label: "允许控制" })
  items.push({ action: "unpair", label: "解除配对" })
  return items
})
const pendingPeers = computed(
  () => status.value?.peers?.filter((peer) => peer.pairingCode) || []
)
// 轮询返回的顺序可能变化，保留用户正在核对的请求。
const pairingRequest = computed((previous) => {
  const requests = status.value?.pairingRequests
  return requests?.find(({ id }) => id === previous?.id) || requests?.[0]
})
watch(
  pairingRequest,
  (request, previous) => {
    if (request?.id === previous?.id) return
    pairingFailure.value = ""
    if (!request) pairingDialog.value.close()
    else if (!pairingDialog.value.open) pairingDialog.value.showModal()
    else pairingTitle.value.focus()
  },
  { flush: "post" }
)
const displayLayout = computed(() => status.value?.sharedLayout || layout.value)
const slots = computed(() => {
  const shared = status.value.sharedLayout
  return displayLayout.value.slots.map((id) => {
    if (!id) return null
    if (id === "local" || id === status.value.localId)
      return {
        id: "local",
        name: status.value.localName || "本机",
        local: true,
        host:
          !shared &&
          (status.value.hosting || status.value.automatic?.role === "source")
      }
    const paired = pairedPeers.value.find((peer) => peer.id === id)
    return shared
      ? {
          id,
          name: shared.names[id],
          host: id === shared.hostId,
          online: shared.connectedIds?.includes(id)
        }
      : paired
  })
})
const controllingId = computed(() => {
  const current = status.value?.sharedLayout?.activeId
  if (current) return current === status.value.localId ? "local" : current
  return status.value?.mode === "controlling" ? status.value.peerId : "local"
})
const ready = computed(() =>
  ["ready", "connected", "controlling", "receiving"].includes(
    status.value?.mode
  )
)
const hostEdges = computed(() => {
  if (!layout.value || status.value?.sharedLayout) return []
  const { slots, twoRows } = layout.value
  const local = slots.indexOf("local")
  if (local < 0) return []
  const columns = twoRows ? 2 : 4
  const edges = new Set()
  for (const [index, id] of slots.entries()) {
    if (!pairedPeers.value.some((peer) => peer.id === id)) continue
    if (Math.floor(local / columns) === Math.floor(index / columns))
      edges.add(index < local ? "left" : "right")
    else if (local % columns === index % columns)
      edges.add(index < local ? "top" : "bottom")
  }
  return [...edges]
})
const stateText = computed(() => {
  const state = status.value
  if (ready.value)
    return state.hosting
      ? `已连接 ${state.connectedPeerIds.length} 台设备`
      : "已连接"
  if (state.paused && state.automatic?.role === "source")
    return "自动连接已暂停"
  if (state.mode === "connecting" || state.automatic?.role === "source")
    return "正在连接对端"
  if (receiverAuthorized.value) return "已授权 · 等待对端连接"
  return "等待连接"
})
const stateDetail = computed(() => {
  const { mode } = status.value
  if (mode === "controlling") return "正在控制对端"
  if (mode === "receiving") return "对端正在控制本机"
  if (mode === "connected") return "等待对端切入"
  if (mode === "ready")
    return hostEdges.value.length
      ? `从本机${hostEdges.value.map((side) => edgeLabels[side]).join("、")}切换`
      : ""
  return ""
})

function cardBadge(device) {
  if (device.host) return device.local ? "主设备 · 本机" : "主设备"
  if (device.local)
    return status.value.mode === "receiving" ? "本机 · 正在接收键鼠" : "本机"
  if (controllingId.value === device.id) return "正在接收键鼠"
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
  slots[target] =
    pairedPeers.value.find((peer) => peer.id === state.automatic?.peerId)?.id ||
    ""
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
  const readPairingRevision = pairingRevision
  try {
    const { data } = await inputShareApi({ action: "status" })
    if (closed) return
    // 已处理的请求不能被更早发出的状态查询重新显示。
    if (readPairingRevision !== pairingRevision)
      data.pairingRequests = status.value.pairingRequests
    status.value = data
    if (!data.supported) return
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

function addDeviceToLayout(id) {
  const next = [...layout.value.slots]
  const index = next.indexOf("")
  if (index < 0 || next.includes(id)) return
  next[index] = id
  void saveLayout({ ...layout.value, slots: next })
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
  if (
    event.button !== 0 ||
    status.value.sharedLayout ||
    !status.value.running ||
    savingLayout.value
  )
    return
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
    void swapSlots(drag.value.index, dropSlot.value)
  }
  cancelDrag()
}

function cancelDrag() {
  drag.value = null
  dropSlot.value = -1
}

function moveWithKeys(event, index) {
  if (event.key === "ContextMenu" || (event.shiftKey && event.key === "F10")) {
    openDeviceMenu(event, slots.value[index]?.id)
    return
  }
  if (status.value.sharedLayout) return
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

// 右键只操作指向的设备，当前正在控制的设备不会改变菜单目标。
async function openDeviceMenu(event, id) {
  if (!pairedPeers.value.some((peer) => peer.id === id)) return
  event.preventDefault()
  const anchor = event.currentTarget
  const bounds = anchor.getBoundingClientRect()
  const x = event.clientX || bounds.left
  const y = event.clientY || bounds.bottom
  deviceMenu.value = {
    id,
    anchor,
    x: Math.max(4, Math.min(x, window.innerWidth - 142)),
    y
  }
  await nextTick()
  const panel = deviceMenuPanel.value
  if (!panel || deviceMenu.value?.anchor !== anchor) return
  deviceMenu.value.y = Math.max(
    4,
    Math.min(y, window.innerHeight - panel.offsetHeight - 4)
  )
  panel.querySelector("button:not(:disabled)")?.focus()
}

function closeDeviceMenu(restoreFocus = false) {
  if (restoreFocus === true) deviceMenu.value?.anchor.focus()
  deviceMenu.value = null
}

function focusMenuItem(event) {
  const items = [
    ...deviceMenuPanel.value.querySelectorAll("button:not(:disabled)")
  ]
  if (!items.length) return
  const direction = event.key === "ArrowUp" ? -1 : 1
  const index = items.indexOf(document.activeElement)
  items[(index + direction + items.length) % items.length].focus()
}

function runDeviceMenuAction(action) {
  const id = deviceMenu.value?.id
  closeDeviceMenu(true)
  if (!id || savingLayout.value) return
  if (action === "remove-layout") {
    const slots = layout.value.slots.map((slot) => (slot === id ? "" : slot))
    void saveLayout({ ...layout.value, slots })
  } else {
    void dispatch(action, { peerId: id })
  }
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
  if (action === "pair") pairFormFailure.value = ""
  if (action === "respond-pairing") pairingFailure.value = ""
  try {
    if (
      action === "start" &&
      !status.value.layout &&
      !(await saveLayout(layout.value))
    )
      return
    await inputShareApi({
      action,
      ...details
    })
    if (action === "pair") pairAddress.value = ""
    if (action === "respond-pairing") {
      pairingRevision++
      status.value.pairingRequests = status.value.pairingRequests.filter(
        ({ id }) => id !== details.requestId
      )
    }
  } catch (error) {
    failure.value = String(error?.message || error)
    if (action === "pair") pairFormFailure.value = failure.value
    if (
      action === "respond-pairing" &&
      pairingRequest.value?.id === details.requestId
    )
      pairingFailure.value = failure.value
  } finally {
    busy.value = ""
    await refresh()
  }
}

onMounted(() => {
  document.addEventListener("pointerdown", closeDeviceMenu)
  async function poll() {
    await refresh()
    if (!closed) timer = setTimeout(poll, status.value?.peerId ? 150 : 750)
  }
  void poll()
})
onBeforeUnmount(() => {
  document.removeEventListener("pointerdown", closeDeviceMenu)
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

  .device-menu {
    position: fixed;
    z-index: 2200;
    min-width: 132px;
    padding: 4px;
    border: 1px solid var(--color-line);
    border-radius: 8px;
    background: var(--color-panel);
    box-shadow: var(--shadow-panel);

    .device-menu-item {
      display: block;
      width: 100%;
      padding: 6px 10px;
      border: 0;
      border-radius: 5px;
      background: transparent;
      color: var(--color-text);
      font: inherit;
      text-align: start;
      cursor: pointer;

      &[data-danger="true"] {
        color: var(--el-color-danger);
      }

      &:hover,
      &:focus-visible {
        background: var(--color-panel-soft);
      }
    }
  }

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

  .pairing-dialog {
    width: min(410px, calc(100% - 32px));
    box-sizing: border-box;
    padding: 22px;
    border: 1px solid var(--color-line);
    border-radius: 12px;
    background: var(--color-panel);
    color: var(--color-text);
    box-shadow: var(--shadow-panel);

    &::backdrop {
      background: rgb(15 23 42 / 28%);
    }

    .pairing-dialog-content {
      display: flex;
      flex-direction: column;
      gap: 12px;

      .pairing-dialog-title {
        margin: 0;
        font-size: var(--font-size-xl);
      }

      .pairing-dialog-description {
        margin: 0;
        color: var(--color-text-muted);
        overflow-wrap: anywhere;
      }

      .pairing-dialog-code {
        display: flex;
        align-items: center;
        justify-content: space-between;
        gap: 12px;
        padding: 10px 12px;
        border-radius: 7px;
        background: var(--color-panel-soft);
        font-size: 13px;

        code {
          color: var(--matrix-blue);
          font-size: 20px;
          letter-spacing: 0.15em;
        }

        .pairing-address {
          font-size: 13px;
          letter-spacing: normal;
          overflow-wrap: anywhere;
        }
      }

      .pair-form-field {
        display: flex;
        flex-direction: column;
        gap: 6px;
        font-size: 13px;

        input {
          min-width: 0;
          padding: 8px 10px;
          border: 1px solid var(--color-line-strong);
          border-radius: 7px;
          background: var(--color-panel);
          color: var(--color-text);
          font: inherit;
        }
      }

      .pairing-dialog-actions {
        display: flex;
        justify-content: flex-end;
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

          &[data-active="true"] {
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

        .paired-device-list {
          display: flex;
          flex-direction: column;
          gap: 4px;
          margin: 0;
          padding: 0;
          list-style: none;

          .paired-device-row {
            display: flex;
            align-items: center;
            gap: 8px;
            min-height: 38px;
            padding: 4px 10px;
            border-radius: 8px;
            background: var(--color-panel-soft);

            .paired-device-name {
              flex: 1;
              min-width: 0;
              overflow-wrap: anywhere;
            }

            .paired-device-status {
              flex: none;
              padding: 2px 8px;
              border-radius: 12px;
              color: var(--color-text-muted);

              &[data-online="true"] {
                background: var(--matrix-green-soft);
                color: var(--matrix-green);
              }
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
