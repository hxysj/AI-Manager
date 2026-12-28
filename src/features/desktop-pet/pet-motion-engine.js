// 通用 60fps 骨骼轨道求值与物理混合引擎，不绑定任何具体角色或动作名。

const CHANNELS = ["x", "y", "rot", "scaleX", "scaleY"]
// 尾巴、飘带、背包与头部采用偏柔的弹簧参数，产生自然的滞后跟随与回弹。
const SECONDARY_BONES = new Set(["tail", "ribbon", "sack", "head"])

export function createNodeTransform() {
  return { x: 0, y: 0, rot: 0, scaleX: 1, scaleY: 1 }
}

export function createSpringState(value = 0) {
  return { value, velocity: 0 }
}

// 半隐式欧拉二阶弹簧阻尼积分器：自带弹性过冲，限制步长避免切后台后发散。
export function stepSpring(state, target, dt, stiffness = 180, damping = 16) {
  const safeDt = Math.min(Math.max(dt || 0, 0), 0.033)
  const force = (target - state.value) * stiffness
  const dampingForce = state.velocity * damping
  state.velocity += (force - dampingForce) * safeDt
  state.value += state.velocity * safeDt
  if (
    Math.abs(target - state.value) < 0.0005 &&
    Math.abs(state.velocity) < 0.0005
  ) {
    state.value = target
    state.velocity = 0
  }
  return state.value
}

function defaultChannelValue(channel) {
  return channel === "scaleX" || channel === "scaleY" ? 1 : 0
}

function applyKeyframeEase(ratio, ease) {
  if (ease === "linear") return ratio
  if (ease === "easeOutBack") {
    const c1 = 1.70158
    const c3 = c1 + 1
    return 1 + c3 * Math.pow(ratio - 1, 3) + c1 * Math.pow(ratio - 1, 2)
  }
  return ratio * ratio * (3 - 2 * ratio)
}

// 评估单个声明式通道：支持常量、波形（sin/cos/absSin/halfSin）、次级谐波与周期关键帧。
function evalChannel(spec, channel, t) {
  if (typeof spec === "number") return spec
  if (!spec || typeof spec !== "object") return defaultChannelValue(channel)

  const base =
    typeof spec.base === "number" ? spec.base : defaultChannelValue(channel)

  if (Array.isArray(spec.keyframes) && spec.keyframes.length) {
    const period = Math.max(0.1, Number(spec.period) || 1)
    const p = (t % period) / period
    const frames = spec.keyframes
    let prev = frames[0]
    let next = frames[frames.length - 1]
    for (let i = 0; i < frames.length; i += 1) {
      if (frames[i].at <= p) prev = frames[i]
      if (frames[i].at >= p) {
        next = frames[i]
        break
      }
    }
    const span = next.at - prev.at
    if (span <= 0) return next.value
    const ratio = (p - prev.at) / span
    const eased = applyKeyframeEase(ratio, next.ease || spec.ease)
    return prev.value + (next.value - prev.value) * eased
  }

  const freq = Number(spec.freq) || 0
  const amp = Number(spec.amp) || 0
  const phase = Number(spec.phase) || 0
  const angle = t * freq + phase
  const harmonicAmp = Number(spec.harmonicAmp) || 0
  const harmonicFreq = Number(spec.harmonicFreq) || freq * 0.43
  const harmonic = harmonicAmp
    ? Math.sin(t * harmonicFreq + phase * 0.7 + 0.8) * harmonicAmp
    : 0

  switch (spec.wave) {
    case "cos":
      return base + Math.cos(angle) * amp + harmonic
    case "absSin":
      return base + Math.abs(Math.sin(angle)) * amp + harmonic
    case "halfSin":
      return base + (Math.sin(angle) + 1) * 0.5 * amp + harmonic
    case "sin":
    default:
      return base + Math.sin(angle) * amp + harmonic
  }
}

// 递归收集骨骼树中的所有节点 ID（包含根节点 root）。
export function collectBoneIds(bones = [], result = ["root"]) {
  for (const bone of bones) {
    if (!bone?.id) continue
    result.push(bone.id)
    if (Array.isArray(bone.children) && bone.children.length) {
      collectBoneIds(bone.children, result)
    }
  }
  return result
}

// 为当前动作计算所有骨骼在时刻 t 的目标变换。
export function sampleActionTransforms(action, boneIds, t) {
  const targets = {}
  const tracks = action?.tracks || {}
  // 双频正弦叠加打破纯正弦节拍感，让待机呼吸更贴近有机节奏。
  const breathe = (Math.sin(t * 2.1) + 0.32 * Math.sin(t * 0.73 + 0.8)) * 0.78

  for (const id of boneIds) {
    const node = createNodeTransform()
    const track = tracks[id]

    // 根节点默认附带轻微呼吸起伏，允许通过 action.breathe = false 关闭。
    if (id === "root" && action?.breathe !== false) {
      node.y = breathe * 1.6
      node.scaleX = 1 - breathe * 0.012
      node.scaleY = 1 + breathe * 0.014
    }

    if (track && typeof track === "object") {
      for (const ch of CHANNELS) {
        if (track[ch] !== undefined) {
          node[ch] = evalChannel(track[ch], ch, t)
        }
      }
    }

    targets[id] = node
  }

  return targets
}

// 骨骼变换融合：传入 velocityMap 时走二阶弹簧阻尼（带次级滞后与弹性过冲），否则回退一阶指数平滑。
export function blendTransforms(currentMap, targetMap, dt, velocityMap = null) {
  const safeDt = Math.min(Math.max(dt || 0, 0), 0.033)
  if (!velocityMap) {
    const alpha = 1 - Math.exp(-safeDt / 0.075)
    for (const [id, target] of Object.entries(targetMap)) {
      if (!currentMap[id]) {
        currentMap[id] = { ...target }
        continue
      }
      const cur = currentMap[id]
      for (const ch of CHANNELS) {
        cur[ch] += (target[ch] - cur[ch]) * alpha
      }
    }
    return
  }

  for (const [id, target] of Object.entries(targetMap)) {
    if (!currentMap[id]) {
      currentMap[id] = { ...target }
      velocityMap[id] = { x: 0, y: 0, rot: 0, scaleX: 0, scaleY: 0 }
      continue
    }
    if (!velocityMap[id]) {
      velocityMap[id] = { x: 0, y: 0, rot: 0, scaleX: 0, scaleY: 0 }
    }
    const cur = currentMap[id]
    const vel = velocityMap[id]
    const isSecondary = SECONDARY_BONES.has(id)
    const stiffness = isSecondary ? 120 : 210
    const damping = isSecondary ? 13 : 21

    for (const ch of CHANNELS) {
      const diff = target[ch] - cur[ch]
      const accel = diff * stiffness - vel[ch] * damping
      vel[ch] += accel * safeDt
      cur[ch] += vel[ch] * safeDt
    }
  }
}

// 通用情绪粒子生成器，按画布尺寸自适应坐标。
export function createParticles(kind, t, canvas = [240, 240]) {
  if (!kind) return []
  const [cw, ch] = canvas
  const cx = cw * 0.5
  const topY = ch * 0.28

  if (kind === "zzz") {
    return [0, 1, 2].map((i) => {
      const p = (t * 0.45 + i * 0.33) % 1
      return {
        key: `z-${i}`,
        type: "text",
        text: i === 2 ? "Z" : "z",
        x: cw * 0.68 + p * 26 + Math.sin(p * 6) * 4,
        y: ch * 0.36 - p * 54,
        scale: 0.7 + p * 0.55,
        opacity: Math.sin(p * Math.PI)
      }
    })
  }
  if (kind === "heart") {
    return [0, 1, 2].map((i) => {
      const p = (t * 0.65 + i * 0.34) % 1
      return {
        key: `h-${i}`,
        type: "heart",
        x: cw * 0.38 + i * (cw * 0.12) + Math.sin(p * 5 + i) * 8,
        y: topY - p * 44,
        scale: 0.6 + Math.sin(p * Math.PI) * 0.5,
        opacity: Math.sin(p * Math.PI)
      }
    })
  }
  if (kind === "sparkle" || kind === "stars") {
    return [0, 1, 2, 3].map((i) => {
      const angle = t * (kind === "stars" ? 4.2 : 2.2) + (i * Math.PI) / 2
      const rx = kind === "stars" ? cw * 0.18 : cw * 0.28
      const ry = kind === "stars" ? ch * 0.05 : ch * 0.19
      return {
        key: `s-${i}`,
        type: "star",
        x: cx + Math.cos(angle) * rx,
        y: (kind === "stars" ? ch * 0.18 : ch * 0.38) + Math.sin(angle) * ry,
        scale: 0.7 + 0.35 * Math.sin(t * 5 + i),
        opacity: 0.85
      }
    })
  }
  if (kind === "note") {
    return [0, 1, 2].map((i) => {
      const p = (t * 0.55 + i * 0.33) % 1
      return {
        key: `n-${i}`,
        type: "text",
        text: i % 2 === 0 ? "♪" : "♫",
        x: cw * 0.28 + i * (cw * 0.22) + Math.sin(p * 6) * 8,
        y: ch * 0.32 - p * 46,
        scale: 0.85 + p * 0.3,
        opacity: Math.sin(p * Math.PI)
      }
    })
  }
  if (kind === "confetti") {
    const colors = ["#f59e0b", "#ef4444", "#3b82f6", "#10b981", "#ec4899"]
    return colors.map((color, i) => {
      const p = (t * 0.8 + i * 0.2) % 1
      const spread = (i - 2) * (cw * 0.12)
      return {
        key: `c-${i}`,
        type: "confetti",
        color,
        x: cx + spread * (0.5 + p),
        y: ch * 0.16 + p * 84 - Math.sin(p * Math.PI) * 34,
        rot: p * 360 + i * 45,
        opacity: Math.sin(p * Math.PI)
      }
    })
  }
  if (kind === "question") {
    const p = (t * 0.5) % 1
    return [
      {
        key: "q-0",
        type: "text",
        text: "?",
        x: cw * 0.72,
        y: ch * 0.22 - Math.sin(p * Math.PI) * 10,
        scale: 1 + Math.sin(p * Math.PI) * 0.2,
        opacity: 0.9
      }
    ]
  }
  if (kind === "sweat") {
    const p = (t * 0.9) % 1
    return [
      {
        key: "w-0",
        type: "drop",
        x: cw * 0.7,
        y: topY + p * 24,
        scale: 0.9,
        opacity: Math.sin(p * Math.PI)
      }
    ]
  }
  return []
}
