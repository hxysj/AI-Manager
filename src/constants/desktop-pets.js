import { ref, shallowReactive } from "vue"
import { isTauri } from "@tauri-apps/api/core"
import { listen } from "@tauri-apps/api/event"
import { request } from "@/api/request"

// 通用桌宠目录加载器：扫描 */pet.json（声明式 60fps 骨骼/姿态包），并向下兼容 */manifest.json（精灵图）。
const petConfigs = import.meta.glob("/src/assets/pets/*/pet.json", {
  eager: true,
  import: "default"
})
const petAssets = import.meta.glob(
  ["/src/assets/pets/*/**/*.{png,webp,svg,riv}", "!/src/assets/pets/*/raw/**"],
  {
    eager: true,
    query: "?url",
    import: "default"
  }
)
const legacyManifests = import.meta.glob("/src/assets/pets/*/manifest.json", {
  eager: true,
  import: "default"
})
const legacySpriteConfigs = import.meta.glob(
  "/src/assets/pets/*/sprite_config.json",
  {
    eager: true,
    import: "default"
  }
)
const legacyImages = import.meta.glob("/src/assets/pets/*/*.webp", {
  eager: true,
  query: "?url",
  import: "default"
})

// 仅用于兼容未自带中文名的旧版 manifest.json 精灵图。
const legacyActionNames = {
  idle: "待机",
  walk: "走路",
  greeting: "打招呼",
  jump: "开心",
  read_book: "看书",
  use_phone: "玩手机",
  sleep: "睡觉",
  think: "思考",
  work: "工作",
  work_laptop: "用电脑",
  exercise: "锻炼",
  salute: "敬礼",
  steal: "偷东西",
  peek: "偷看",
  run: "跑步",
  wake_up: "醒来"
}

const legacyTriggers = {
  idle: "idle",
  drag: "walk",
  hover: "salute",
  edge_peek: "peek",
  ai_think: "think",
  ai_work: "work_laptop",
  ai_reply: "think",
  poke_combo: "jump",
  care_play: "jump",
  care_rest: "sleep"
}

function resolvePetAsset(directory, relPath) {
  if (!relPath || typeof relPath !== "string") return ""
  if (/^(https?:|data:|blob:|\/)/.test(relPath)) return relPath
  const normalized = relPath.replace(/^\.\//, "")
  return petAssets[`${directory}/${normalized}`] || ""
}

function hydrateBones(bones, resolveAsset) {
  if (!Array.isArray(bones)) return []
  return bones
    .filter((bone) => bone && bone.id)
    .map((bone) => {
      const slots = {}
      if (bone.slots && typeof bone.slots === "object") {
        for (const [slotKey, relPath] of Object.entries(bone.slots)) {
          const url = resolveAsset(relPath)
          if (url) slots[slotKey] = url
        }
      }
      return {
        ...bone,
        src: resolveAsset(bone.src),
        slots,
        children: hydrateBones(bone.children, resolveAsset)
      }
    })
}

function normalizeDeclarativePet(
  config,
  dirId,
  resolveAsset,
  source = "builtin"
) {
  const bones = hydrateBones(config?.bones, resolveAsset)
  const rawActions = Array.isArray(config?.actions) ? config.actions : []
  const animations = rawActions
    .filter((act) => act && act.id)
    .map((act) => ({
      ...act,
      name: act.name || act.id.replace(/[_-]/g, " "),
      poseSrc: resolveAsset(act.poseSrc),
      staticOverlaySrc: resolveAsset(act.staticOverlaySrc)
    }))

  const riveSrc = resolveAsset(config?.rive?.src)
  const previewUrl = resolveAsset(config?.previewSrc)
  const isRive = config?.renderer === "rive" || Boolean(riveSrc)
  const hasVisual =
    (isRive && Boolean(riveSrc)) ||
    bones.some((b) => b.src) ||
    animations.some((act) => act.poseSrc)
  if (!hasVisual || !animations.length) return null

  const normalized = {
    id: config?.id || dirId,
    renderer: isRive ? "rive" : "pet-rig",
    source,
    name: config?.name || dirId.replace(/[_-]/g, " "),
    description:
      config?.description || "可爱的桌面宠物，会在桌面上陪伴你的日常使用。",
    canvas: Array.isArray(config?.canvas) ? config.canvas : [240, 240],
    previewUrl,
    bones,
    triggers: config?.triggers || {},
    actionCount: animations.length,
    animations
  }

  if (isRive) {
    normalized.rive = {
      src: riveSrc,
      artboard: config?.rive?.artboard || "",
      stateMachine: config?.rive?.stateMachine || "PetFSM",
      inputs: {
        action: "actionCode",
        dragging: "isDragging",
        dragTilt: "dragTilt",
        lookX: "lookX",
        lookY: "lookY",
        poke: "poke",
        land: "land",
        ...(config?.rive?.inputs || {})
      }
    }
  }

  return normalized
}

// 加载声明式 pet.json 桌宠包：新增宠物只需放入目录和 JSON，无需修改框架代码。
const declarativePets = Object.entries(petConfigs)
  .sort(([left], [right]) => left.localeCompare(right))
  .map(([configPath, config]) => {
    const directory = configPath.slice(0, configPath.lastIndexOf("/"))
    const dirId = directory.split("/").at(-1)
    return normalizeDeclarativePet(
      config,
      dirId,
      (relPath) => resolvePetAsset(directory, relPath),
      "builtin"
    )
  })
  .filter(Boolean)

// 向下兼容旧版 manifest.json + sprite_config.json 精灵图桌宠。
const legacySpritePets = Object.entries(legacyManifests)
  .sort(([left], [right]) => left.localeCompare(right))
  .map(([manifestPath, manifest]) => {
    const directory = manifestPath.slice(0, manifestPath.lastIndexOf("/"))
    const id = directory.split("/").at(-1)
    const config = legacySpriteConfigs[`${directory}/sprite_config.json`]
    const animations = Object.entries(manifest)
      .map(([action, item]) => {
        const sprite = config?.actions?.[action]
        if (!sprite) return null
        const frameDuration = sprite.frameDurationMs
        return {
          id: action,
          name: legacyActionNames[action] || action.replace(/[_-]/g, " "),
          url: legacyImages[`${directory}/${item.file}`],
          sheetWidth: sprite.sheetWidth,
          sheetHeight: sprite.sheetHeight,
          staticFrame: sprite.staticFrame,
          frames: sprite.frameRects,
          frameWidth:
            Math.max(...sprite.frameRects.map((frame) => frame.width)) +
            (sprite.staticFrame ? sprite.staticFrame.width : 0),
          frameHeight: Math.max(
            ...sprite.frameRects.map((frame) => frame.height)
          ),
          frameDuration,
          duration: sprite.frameCount * frameDuration,
          weight:
            action === "idle" || action === "peek" || action === "wake_up"
              ? 0
              : 10,
          next: action === "sleep" ? "wake_up" : undefined,
          boostWhen:
            action === "sleep" ? ["low_energy", "late_night"] : undefined
        }
      })
      .filter((animation) => animation && animation.url)

    return {
      id,
      renderer: "sprite",
      source: "builtin",
      name:
        id === "monkey_animations"
          ? "小猴子（经典帧动画）"
          : id.replace(/[_-]/g, " "),
      description: "机灵可爱的桌宠，会在桌面上做各种有趣的动作。",
      triggers: legacyTriggers,
      actionCount: animations.length,
      animations
    }
  })
  .filter((pet) => pet.animations.length)

const builtInDesktopPets = [...declarativePets, ...legacySpritePets]

// 使用 shallowReactive 数组保证现有 desktopPets 消费方无需改用 .value 即可响应热加载更新。
export const desktopPets = shallowReactive([...builtInDesktopPets])
export const desktopPetPackVersion = ref("")

let refreshSequence = 0
let updateListenerStarted = false

function resolveExternalAssetUrl(value) {
  if (!value || typeof value !== "string") return ""
  if (
    /^data:(image\/(png|webp|svg\+xml)|application\/octet-stream);base64,/.test(
      value
    )
  ) {
    return value
  }
  if (
    /^(http:\/\/mt-plugin\.localhost|mt-plugin:\/\/localhost)\//.test(value)
  ) {
    return value
  }
  return ""
}

function mergeDesktopPets(pluginList, customList) {
  const merged = builtInDesktopPets.map((pet) => pet)
  const indexById = new Map(merged.map((pet, idx) => [pet.id, idx]))

  const applyList = (list, source) => {
    for (const raw of list) {
      const normalized = normalizeDeclarativePet(
        raw,
        raw?.id || `${source}_pet`,
        resolveExternalAssetUrl,
        source
      )
      if (!normalized) continue
      if (indexById.has(normalized.id)) {
        // 优先级：用户工作区自定义 > 内置资源插件热更新 > 离线内置种子。
        merged[indexById.get(normalized.id)] = normalized
      } else {
        indexById.set(normalized.id, merged.length)
        merged.push(normalized)
      }
    }
  }

  applyList(pluginList, "plugin")
  applyList(customList, "custom")

  desktopPets.splice(0, desktopPets.length, ...merged)
  return desktopPets
}

// 静默资源包更新完成后自动刷新当前窗口与悬浮窗里的桌宠清单。
function ensureUpdateListener() {
  if (updateListenerStarted || !isTauri()) return
  updateListenerStarted = true
  listen("desktop-pets:updated", () => {
    refreshCustomDesktopPets().catch(() => {})
  }).catch(() => {
    updateListenerStarted = false
  })
}

ensureUpdateListener()

// 扫描内置资源插件（desktop-pets）与工作区 pets/*/pet.json 并合并进响应式桌宠列表。
export async function refreshCustomDesktopPets() {
  if (!isTauri()) return desktopPets
  ensureUpdateListener()
  const sequence = ++refreshSequence
  const [pluginRes, customRes] = await Promise.all([
    request("desktop-pet:list-plugin").catch(() => null),
    request("desktop-pet:list-custom").catch(() => [])
  ])
  if (sequence !== refreshSequence) return desktopPets
  desktopPetPackVersion.value =
    typeof pluginRes?.version === "string" ? pluginRes.version : ""
  const pluginList = Array.isArray(pluginRes?.pets) ? pluginRes.pets : []
  const customList = Array.isArray(customRes) ? customRes : []
  return mergeDesktopPets(pluginList, customList)
}

// 上次选择失效或首次启用时，统一回到目录中的第一只桌宠。
export function getDesktopPet(id) {
  return desktopPets.find((pet) => pet.id === id) || desktopPets[0] || null
}
