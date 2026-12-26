// 通用 60fps 骨骼轨道求值与物理混合引擎，不绑定任何具体角色或动作名。

const CHANNELS = ["x", "y", "rot", "scaleX", "scaleY"]

export function createNodeTransform() {
  return { x: 0, y: 0, rot: 0, scaleX: 1, scaleY: 1 }
}

function defaultChannelValue(channel) {
  return channel === "scaleX" || channel === "scaleY" ? 1 : 0
}

// 评估单个声明式通道：支持常量、波形（sin/cos/absSin/halfSin）与周期关键帧。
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
    const smooth = ratio * ratio * (3 - 2 * ratio)
    return prev.value + (next.value - prev.value) * smooth
  }

  const freq = Number(spec.freq) || 0
  const amp = Number(spec.amp) || 0
  const phase = Number(spec.phase) || 0
  const angle = t * freq + phase

  switch (spec.wave) {
    case "cos":
      return base + Math.cos(angle) * amp
    case "absSin":
      return base + Math.abs(Math.sin(angle)) * amp
    case "halfSin":
      return base + (Math.sin(angle) + 1) * 0.5 * amp
    case "sin":
    default:
      return base + Math.sin(angle) * amp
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
  const breathe = Math.sin(t * 2.4)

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

// 指数阻尼插值：任意动作与任意骨骼数都在 ~220ms 内平滑融合，帧率无关。
export function blendTransforms(currentMap, targetMap, dt) {
  const alpha = 1 - Math.exp(-Math.min(dt, 0.05) / 0.075)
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
