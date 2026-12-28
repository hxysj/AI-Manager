import { computed, onBeforeUnmount, ref, watch } from 'vue'

function randomBetween(min, max) {
  return min + Math.random() * (max - min)
}

function getActiveConditions(care) {
  const active = new Set()
  if (care && Number.isFinite(care.energy) && care.energy < 30) {
    active.add('low_energy')
  }
  if (care && Number.isFinite(care.mood) && care.mood < 30) {
    active.add('low_mood')
  }
  if (care && Number.isFinite(care.satiety) && care.satiety < 30) {
    active.add('low_satiety')
  }
  const hour = new Date().getHours()
  if (hour >= 23 || hour < 6) {
    active.add('late_night')
  }
  return active
}

const AI_ACTIVE_TRIGGERS = new Set(['ai_think', 'ai_reply', 'ai_work'])

function isAiActiveTrigger(trigger) {
  return AI_ACTIVE_TRIGGERS.has(trigger)
}

export function usePetFsm(options) {
  const autoActionId = ref('')
  const careActionId = ref('')
  const reactionActionId = ref('')
  const pokeCount = ref(0)
  const landImpulse = ref(0)
  let idleTimer = null
  let careTimer = null
  let reactionTimer = null
  let lastAutoAction = ''
  let lastClickAt = 0
  let shakeAccum = 0
  let lastVxSign = 0
  let disposed = false

  const actionMap = computed(() => {
    const map = new Map()
    for (const item of options.pet.value?.animations || []) {
      if (item?.id) map.set(item.id, item)
    }
    return map
  })

  const triggers = computed(() => options.pet.value?.triggers || {})

  const idleId = computed(() => {
    const declared = triggers.value.idle
    if (declared && actionMap.value.has(declared)) return declared
    if (actionMap.value.has('idle')) return 'idle'
    return options.pet.value?.animations?.[0]?.id || ''
  })

  // 将语义事件（如 drag / hover / care_feed）解析为当前桌宠声明的具体动作 ID。
  function resolveTrigger(triggerName, fallback = '') {
    if (!triggerName) return fallback
    const mapped = triggers.value[triggerName]
    if (mapped && actionMap.value.has(mapped)) return mapped
    if (actionMap.value.has(triggerName)) return triggerName
    return fallback
  }

  function resolveAction(actionId, fallback = idleId.value) {
    if (actionId && actionMap.value.has(actionId)) return actionId
    if (fallback && actionMap.value.has(fallback)) return fallback
    return idleId.value
  }

  function triggerReaction(triggerName, durationMs = 2600) {
    clearTimeout(reactionTimer)
    const resolved = resolveTrigger(triggerName, '')
    if (!resolved) return
    reactionActionId.value = resolved
    reactionTimer = setTimeout(() => {
      reactionActionId.value = ''
    }, durationMs)
  }

  // 单击轻弹、1.5 秒内连点 3 次触发宠物的 poke_combo 语义彩蛋。
  function handlePoke() {
    const now = Date.now()
    pokeCount.value = now - lastClickAt <= 1500 ? pokeCount.value + 1 : 1
    lastClickAt = now
    landImpulse.value += 1
    if (pokeCount.value >= 3) {
      pokeCount.value = 0
      triggerReaction('poke_combo', 2800)
    }
  }

  function pickNextIdleAction() {
    const conditions = getActiveConditions(options.care.value)
    const actions = options.pet.value?.animations || []
    const candidates = actions
      .filter(
        item =>
          item.id !== idleId.value &&
          item.id !== lastAutoAction &&
          (item.weight ?? 0) > 0
      )
      .map(item => {
        let weight = Number(item.weight) || 1
        const boosts = Array.isArray(item.boostWhen) ? item.boostWhen : []
        if (boosts.some(cond => conditions.has(cond))) {
          weight *= 3.5
        }
        return { item, weight }
      })

    if (!candidates.length) return idleId.value
    const total = candidates.reduce((sum, entry) => sum + entry.weight, 0)
    let cursor = Math.random() * total
    for (const entry of candidates) {
      cursor -= entry.weight
      if (cursor <= 0) return entry.item.id
    }
    return candidates[candidates.length - 1].item.id
  }

  function getActionHoldMs(actionId) {
    const act = actionMap.value.get(actionId)
    if (Array.isArray(act?.duration) && act.duration.length === 2) {
      return randomBetween(act.duration[0], act.duration[1])
    }
    if (typeof act?.duration === 'number' && act.duration > 0) {
      return Math.max(2400, act.duration * Math.max(2, Math.ceil(3600 / act.duration)))
    }
    return randomBetween(3600, 6200)
  }

  function scheduleNextStep() {
    clearTimeout(idleTimer)
    if (
      disposed ||
      options.paused.value ||
      options.action.value ||
      options.dragging.value ||
      reactionActionId.value ||
      careActionId.value ||
      isAiActiveTrigger(options.trigger.value)
    ) {
      return
    }

    const current = actionMap.value.get(autoActionId.value)

    // 动作声明了 next 衔接（如 sleep -> wake_up）时按序串联。
    if (current?.next && actionMap.value.has(current.next)) {
      idleTimer = setTimeout(() => {
        lastAutoAction = autoActionId.value
        autoActionId.value = current.next
        scheduleNextStep()
      }, getActionHoldMs(autoActionId.value))
      return
    }

    if (autoActionId.value && autoActionId.value !== idleId.value) {
      idleTimer = setTimeout(() => {
        autoActionId.value = idleId.value
        scheduleNextStep()
      }, getActionHoldMs(autoActionId.value))
      return
    }

    // 待机枢纽保持 6~13 秒后再按权重挑选下一个动作。
    idleTimer = setTimeout(() => {
      const nextId = pickNextIdleAction()
      lastAutoAction = nextId
      autoActionId.value = nextId
      scheduleNextStep()
    }, randomBetween(6000, 13000))
  }

  // 监测拖拽横向剧烈晃动，超过阈值触发 shake_dizzy 语义事件。
  watch(
    () => options.dragVelocity.value?.x || 0,
    vx => {
      if (!options.dragging.value) {
        shakeAccum = 0
        lastVxSign = 0
        return
      }
      const speed = Math.abs(vx)
      const sign = vx > 4 ? 1 : vx < -4 ? -1 : 0
      if (sign && lastVxSign && sign !== lastVxSign && speed > 14) {
        shakeAccum += speed
      } else {
        shakeAccum = Math.max(0, shakeAccum - 3)
      }
      if (sign) lastVxSign = sign
      if (shakeAccum > 95) {
        shakeAccum = 0
        triggerReaction('shake_dizzy', 2800)
      }
    }
  )

  watch(
    () => options.dragging.value,
    (active, prev) => {
      if (!active && prev) {
        landImpulse.value += 1
        shakeAccum = 0
        lastVxSign = 0
      }
      scheduleNextStep()
    }
  )

  // 使用保存时间同步桌面与详情预览，将照料类型映射为 care_<type> 语义触发器。
  watch(
    [
      () => options.pet.value?.id,
      () => options.care.value?.lastAction,
      () => options.care.value?.updatedAt
    ],
    ([, action, updatedAt]) => {
      clearTimeout(careTimer)
      careActionId.value = ''
      if (!action || !updatedAt) return
      const remaining = 6000 - Math.max(0, Date.now() - updatedAt)
      if (remaining <= 0) return
      const resolved =
        resolveTrigger(`care_${action}`, '') || resolveTrigger(action, '')
      careActionId.value = resolved
      if (resolved) {
        careTimer = setTimeout(() => {
          careActionId.value = ''
          scheduleNextStep()
        }, remaining)
      }
    },
    { immediate: true }
  )

  watch(
    () => options.pet.value?.id,
    () => {
      clearTimeout(reactionTimer)
      autoActionId.value = idleId.value
      reactionActionId.value = ''
      pokeCount.value = 0
      lastClickAt = 0
      shakeAccum = 0
      lastVxSign = 0
      lastAutoAction = ''
      scheduleNextStep()
    },
    { immediate: true }
  )

  watch(
    [
      () => options.paused.value,
      () => options.action.value,
      () => options.trigger.value,
      reactionActionId,
      careActionId
    ],
    () => {
      scheduleNextStep()
    }
  )

  // 严格优先级：显式预览动作 > 拖拽拎起 > AI 活跃态 > 彩蛋反馈 > 养成照料 > 被动环境触发器 > 自主状态机。
  const currentActionId = computed(() => {
    if (options.action.value) {
      return resolveAction(options.action.value)
    }
    if (options.dragging.value) {
      return resolveTrigger('drag', idleId.value)
    }
    const trigger = options.trigger.value
    if (isAiActiveTrigger(trigger)) {
      const resolved = resolveTrigger(trigger, '')
      if (resolved) return resolved
    }
    if (reactionActionId.value) {
      return resolveAction(reactionActionId.value)
    }
    if (careActionId.value) {
      return resolveAction(careActionId.value)
    }
    if (trigger) {
      const resolved = resolveTrigger(trigger, '')
      if (resolved) return resolved
    }
    return resolveAction(autoActionId.value)
  })

  onBeforeUnmount(() => {
    disposed = true
    clearTimeout(idleTimer)
    clearTimeout(careTimer)
    clearTimeout(reactionTimer)
  })

  return {
    currentActionId,
    landImpulse,
    handlePoke,
    triggerReaction
  }
}
