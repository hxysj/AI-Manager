import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  watch
} from "vue"
import { invoke } from "@tauri-apps/api/core"
import { subscribeReady } from "@/api/request"
import {
  councilRoles,
  councilTaskStatus,
  runDeliberation,
  validCouncilRoster
} from "./council"
import {
  deleteCouncilRecord,
  loadCouncilRecords,
  saveCouncilRecord
} from "./council-records"
import { modelName, models } from "./models"

function createWorkState(mode, presetId) {
  // 两个工作模式分别保留草稿、历史记录和当前议题。
  return reactive({
    mode,
    presetId,
    activeId: crypto.randomUUID(),
    selected: null,
    comparisonId: "",
    council: null,
    draftCouncilModels: {},
    consultationReferences: "",
    decisionNote: "",
    turns: [],
    question: "",
    followup: null,
    notice: ""
  })
}

export function useZhishuWorkspace() {
  const pages = [
    {
      id: "consultation",
      label: "集贤院",
      group: "工作模式",
      icon: "▤"
    },
    {
      id: "council",
      label: "政事堂",
      icon: "▦"
    },
    {
      id: "connections",
      label: "通政司",
      group: "机构管理",
      icon: "⌘"
    },
    {
      id: "archive",
      label: "史馆",
      group: "档案",
      icon: "▣"
    }
  ]
  const historyKey = "zhishu:web-consultations"
  const presetsKey = "zhishu:council-presets"
  const consultationSelectionKey = "zhishu:last-consultation-providers"
  const deepSeekModesKey = "zhishu:deepseek-workspace-modes"
  const doubaoModesKey = "zhishu:doubao-workspace-modes"
  const qianwenModesKey = "zhishu:qianwen-workspace-modes"
  const defaultPresetId = "__default__"
  const extensionUpdateNotice =
    "Chrome 正在运行旧版智枢扩展，请在 chrome://extensions 重新加载智枢 1.3.1。"
  const profiles = ref([])
  const onlineProfiles = ref([])
  const profile = ref("")
  const states = ref({})
  const modelStates = ref({})
  const modelLoginStates = ref({})
  const deliberationAvailable = ref(false)
  const readyModels = computed(() =>
    models.filter((model) => isModelReady(model.id))
  )
  const connectionProviders = ref([])
  const connectionPresetId = ref("")
  const openedTabs = new Map()
  const historyOpen = ref(false)
  const historyError = ref("")
  const mode = ref("consultation")
  const page = ref("consultation")
  const workByMode = {
    consultation: createWorkState("consultation", defaultPresetId),
    council: createWorkState("council", defaultPresetId)
  }
  // 工作区保留各自的发问设置，新建议题时沿用当前工作区的选项。
  const deepSeekModesByWork = reactive({
    consultation: { deepThinking: false, smartSearch: true },
    council: { deepThinking: false, smartSearch: true },
    councilSeats: {}
  })
  const deepSeekModes = computed(() => deepSeekModesByWork[mode.value])
  const doubaoModesByWork = reactive({
    consultation: "quick",
    council: "quick",
    councilSeats: {}
  })
  const doubaoMode = computed(() => doubaoModesByWork[mode.value])
  const defaultQianwenSettings = () => ({
    model: "Qwen-快速",
    conversationMode: "quick",
    thinkingResearch: false,
    toolMode: "none"
  })
  const qianwenModesByWork = reactive({
    consultation: defaultQianwenSettings(),
    council: defaultQianwenSettings(),
    councilSeats: {}
  })
  const qianwenSettings = computed(() => qianwenModesByWork[mode.value])
  const currentWork = computed(() => workByMode[mode.value])
  // 页面读写当前模式，异步任务保留启动时的会话状态。
  const workField = (key) =>
    computed({
      get: () => currentWork.value[key],
      set: (value) => {
        currentWork.value[key] = value
      }
    })
  const lastConsultationSelection = ref(null)
  const selected = computed({
    get: () => {
      const ids =
        workByMode.consultation.selected ?? lastConsultationSelection.value
      return readyModels.value
        .filter(({ id }) => !ids || ids.includes(id))
        .map(({ id }) => id)
    },
    set: (ids) => {
      // 已选学士暂时离线时隐藏，其他勾选操作保留这部分选择。
      const previous =
        workByMode.consultation.selected ??
        lastConsultationSelection.value ??
        []
      workByMode.consultation.selected = [
        ...ids,
        ...previous.filter((id) => !isModelReady(id))
      ]
    }
  })
  const activeId = workField("activeId")
  const answerColumns = ref(3)
  const comparisonId = workField("comparisonId")
  const roundDetails = ref(null)
  const archiveFilter = ref("council")
  const records = ref([])
  const deletingCouncilId = ref("")
  const presets = ref([])
  const presetId = workField("presetId")
  const presetDraft = ref(null)
  const presetError = ref("")
  const savingPreset = ref(false)
  const council = workField("council")
  const draftCouncilModels = workField("draftCouncilModels")
  const consultationReferences = workField("consultationReferences")
  const decisionNote = workField("decisionNote")
  const turns = workField("turns")
  const question = workField("question")
  const followup = workField("followup")
  const composer = ref(null)
  const notice = workField("notice")
  const refreshing = ref(false)
  const linking = ref(false)
  const workingMode = ref("")
  const working = computed(() => Boolean(workingMode.value))
  const councilWorking = computed(() => workingMode.value === "council")
  const opening = ref(false)
  const activeRequests = new Map()
  const responseSaveTimers = new Map()
  let unlisten
  let interval
  let disposed = false
  let refreshQueued = false

  const activeProfile = computed(() =>
    profiles.value.find((item) => item.id === profile.value)
  )
  const connected = computed(() => onlineProfiles.value.includes(profile.value))
  const onlineModelCount = computed(
    () => models.filter((model) => isModelReady(model.id)).length
  )
  const activePage = computed(() =>
    pages.find((item) => item.id === page.value)
  )
  const isWorkPage = computed(() =>
    ["consultation", "council"].includes(page.value)
  )
  const archiveRecords = computed(() =>
    records.value.filter((item) => item.council)
  )
  const currentPresets = presets
  // 侧栏在其他页面也要读取政事堂自己的组合和席位。
  const councilWork = workByMode.council
  const usingDefaultPreset = computed(
    () => councilWork.presetId === defaultPresetId
  )
  const activePreset = computed(() => {
    if (!usingDefaultPreset.value)
      return currentPresets.value.find(
        (item) => item.id === councilWork.presetId
      )
    const providers = readyModels.value.map((model) => model.id)
    const members = providers.length
      ? councilRoles
          .slice(0, Math.max(3, providers.length))
          .map(({ id }, index) => ({
            role: id,
            provider: providers[index % providers.length]
          }))
      : []
    return { id: defaultPresetId, members }
  })
  const councilMembers = computed(
    () => councilWork.council?.members || activePreset.value?.members || []
  )
  const scopeMembers = computed(() => {
    if (mode.value === "council") {
      return councilMembers.value.map((member) => ({
        ...member,
        id: member.role,
        provider: council.value
          ? member.provider
          : (draftCouncilModels.value[member.role] ?? member.provider)
      }))
    }
    return readyModels.value.map(({ id }) => ({
      id,
      provider: id
    }))
  })
  const councilSeatCount = computed(() => councilMembers.value.length)
  const councilRecordCount = computed(
    () => records.value.filter((item) => item.council?.ruling).length
  )
  const visibleTurns = turns
  const consultationRecords = computed(() =>
    records.value.filter((item) => !item.council)
  )
  const comparedTurn = computed(() =>
    turns.value.find((turn) => turn.id === comparisonId.value)
  )
  const adoptedAnswers = computed(() =>
    turns.value.flatMap((turn) =>
      turn.answers.filter((answer) => answer.adopted && answer.text)
    )
  )
  const composingProviders = computed(() =>
    followup.value ? [followup.value.provider] : selected.value
  )
  const awaitingDecision = computed(
    () => councilTaskStatus(council.value) === "ready_to_archive"
  )
  const canSwitchCouncilModel = computed(
    () =>
      connected.value &&
      !working.value &&
      !opening.value &&
      !linking.value &&
      !awaitingDecision.value &&
      !council.value?.ruling
  )
  const canSend = computed(
    () =>
      connected.value &&
      !working.value &&
      !opening.value &&
      Boolean(question.value.trim()) &&
      (mode.value === "council"
        ? council.value
          ? councilTaskStatus(council.value) === "awaiting_input" &&
            council.value.profile === profile.value
          : validCouncilRoster(scopeMembers.value) &&
            scopeMembers.value.every((member) => isModelReady(member.provider))
        : followup.value
          ? followup.value.binding.profile === profile.value
          : selected.value.length > 0)
  )
  const emptyMessage = computed(() => {
    if (!connected.value) return "连接 Chrome，并打开你要使用的 AI 网页。"
    if (!readyModels.value.length)
      return "请在通政司打开并登录要使用的网页 AI。"
    return "请选择参与策问的在线学士。"
  })

  function browser(action, params) {
    return invoke("dispatch_api", {
      channel: `zhishu:${action}`,
      payload: params
    })
  }

  function modelStatus(provider) {
    return connected.value ? modelStates.value[provider] : "disconnected"
  }

  function modelLoginState(provider) {
    const value = modelLoginStates.value[provider]
    return typeof value === "boolean" ? value : null
  }

  function modelLoginLabel(provider) {
    if (provider !== "qianwen") return ""
    const state = modelLoginState(provider)
    return state === true
      ? "已登录"
      : state === false
        ? "未登录 · 访客可用"
        : "登录状态未知"
  }

  function isModelReady(provider) {
    return modelStatus(provider) === "ready"
  }

  function changeCouncilModel(role, provider) {
    if (!canSwitchCouncilModel.value || !isModelReady(provider)) return
    const session = council.value
    const member = (session?.members || scopeMembers.value).find(
      (item) => item.role === role
    )
    if (!member || member.provider === provider) return

    // 模型变更后，下次发送按新模型建立该官员的网页会话。
    openedTabs.delete(role)
    delete states.value[role]
    if (session) {
      member.provider = provider
      member.binding = null
      saveHistory()
    } else {
      draftCouncilModels.value[role] = provider
    }
    void refresh()
  }

  function memberStatus(member) {
    if (connected.value && member.binding)
      return states.value[member.id]?.status
    return modelStatus(member.provider)
  }

  function memberTab(id, provider, binding) {
    const opened = openedTabs.get(id)
    const state = states.value[id]
    return (
      binding?.tabId ||
      (opened?.provider === provider ? opened.tabId : undefined) ||
      (state?.provider === provider ? state.tabId : undefined)
    )
  }

  async function fetchModelStates(profileId, providers) {
    if (!providers.length) return []
    const result = await browser("web-status", {
      profile: profileId,
      availabilityOnly: true,
      members: providers.map((provider) => ({ id: provider, provider }))
    })
    if (
      result.some((item) => item.workspaceProtocol !== 2) ||
      providers.some(
        (provider) => !result.some((item) => item.provider === provider)
      )
    ) {
      throw new Error(extensionUpdateNotice)
    }
    if (profileId === profile.value)
      deliberationAvailable.value = result.every(
        (item) => item.deliberationProtocol === 3
      )
    return result
  }

  function openWorkspacePage(next) {
    page.value = next
    if (isWorkPage.value && mode.value !== next) {
      mode.value = next
      states.value = {}
    }
    if (next === "connections" || isWorkPage.value) void refresh()
  }

  function canOpenWorkRecord(item) {
    const recordMode = item.council ? "council" : "consultation"
    return (
      item.id !== deletingCouncilId.value &&
      !opening.value &&
      !linking.value &&
      (recordMode !== workingMode.value ||
        item.id === workByMode[recordMode].activeId)
    )
  }

  function openWorkRecord(item) {
    if (!canOpenWorkRecord(item)) return
    openWorkspacePage(item.council ? "council" : "consultation")
    // 打开正在运行的记录时回到实时页面，避免用旧快照覆盖任务。
    if (workingMode.value !== mode.value) selectSession(item)
  }

  function openConsultation(item) {
    historyOpen.value = false
    historyError.value = ""
    selectSession(item)
  }

  function draftQuestion(text) {
    followup.value = null
    question.value = text
    composer.value?.focus()
  }

  // 议题输入框随页面挂载，交给工作区处理填入和聚焦。
  function setComposer(element) {
    composer.value = element
  }

  function toggleAdoption(answer) {
    answer.adopted = !answer.adopted
    answer.carryNext = answer.adopted
    saveHistory()
  }

  function toggleCarry(answer) {
    answer.carryNext = !answer.carryNext
    saveHistory()
  }

  function presentConsultation() {
    const issue = question.value.trim() || turns.value.at(-1)?.question
    if (!issue) return
    const references = adoptedAnswers.value
      .map(
        (answer) =>
          `${modelName(answer.provider)}：${answer.text.slice(0, 300)}`
      )
      .join("\n")
    openWorkspacePage("council")
    presetId.value = defaultPresetId
    newSession()
    question.value = issue.slice(0, 6000)
    // 转呈时把已采纳的回答节选一并交给政事堂。
    consultationReferences.value = references.slice(0, 1200)
  }

  function openConnectionPages(providers) {
    // 通政司按网站打开页面，同一模型分给多个席位时只连接一次。
    return openModels(
      [...new Set(providers)].map((provider) => ({ id: provider, provider })),
      false
    )
  }

  function openConnectionPreset() {
    const preset = currentPresets.value.find(
      (item) => item.id === connectionPresetId.value
    )
    if (preset)
      return openConnectionPages(
        preset.members.map((member) => member.provider)
      )
  }

  async function refresh(provider) {
    if (disposed) return
    if (refreshing.value) {
      refreshQueued = true
      return
    }
    refreshing.value = true
    try {
      const [available, online] = await Promise.all([
        browser("profiles"),
        browser("web-profiles")
      ])
      if (disposed) return
      profiles.value = available
      onlineProfiles.value = online
      if (!available.some((item) => item.id === profile.value)) {
        profile.value = online[0] || available[0]?.id || ""
      }
      if (!connected.value) {
        states.value = {}
        modelStates.value = {}
        modelLoginStates.value = {}
        return
      }
      const current = profile.value
      const members = scopeMembers.value
      const providers = provider
        ? [provider]
        : presetDraft.value ||
            page.value === "connections" ||
            mode.value === "consultation" ||
            (page.value === "council" && !working.value) ||
            (usingDefaultPreset.value && !council.value)
          ? models.map((model) => model.id)
          : [...new Set(members.map((member) => member.provider))]
      const [result, availability] = await Promise.all([
        members.length
          ? browser("web-status", {
              profile: current,
              members: members.map(({ id, provider, binding }) => ({
                id,
                provider,
                tabId: memberTab(id, provider, binding),
                sessionId: binding?.sessionId
              }))
            })
          : [],
        fetchModelStates(current, providers)
      ])
      if (disposed || current !== profile.value) return
      for (const item of availability) {
        modelStates.value[item.provider] = item.status
        if (typeof item.loggedIn === "boolean")
          modelLoginStates.value[item.provider] = item.loggedIn
        else delete modelLoginStates.value[item.provider]
      }
      if (providers.length && notice.value.endsWith(extensionUpdateNotice))
        notice.value = ""
      if (members === scopeMembers.value) {
        states.value = Object.fromEntries(
          result.map((item) => [item.memberId, item])
        )
      }
    } catch (error) {
      if (!disposed) {
        modelStates.value = {}
        modelLoginStates.value = {}
        states.value = {}
        notice.value = String(error?.message || error)
      }
    } finally {
      refreshing.value = false
      if (refreshQueued) {
        refreshQueued = false
        void refresh()
      }
    }
  }

  async function connectProfile() {
    if (linking.value || !activeProfile.value) return
    linking.value = true
    notice.value = ""
    try {
      await browser(activeProfile.value.installed ? "pair" : "setup", {
        profile: profile.value
      })
      notice.value = "请在 Chrome 打开的页面完成智枢扩展配对。"
      await refresh()
    } catch (error) {
      notice.value = String(error?.message || error)
    } finally {
      linking.value = false
    }
  }

  function openModelPage(provider) {
    // 状态列表只有模型标识，打开网页时明确传入扩展使用的 provider。
    return openModels([{ id: provider, provider }], false)
  }

  function councilDeepSeekModes(role) {
    // 未设置的席位沿用升级前的政事堂选项。
    return deepSeekModesByWork.councilSeats[role] ?? deepSeekModesByWork.council
  }

  function toggleDeepSeekMode(key, role) {
    if (
      working.value ||
      opening.value ||
      (key !== "deepThinking" && key !== "smartSearch")
    )
      return
    if (role) {
      if (
        mode.value !== "council" ||
        !scopeMembers.value.some(
          (member) => member.role === role && member.provider === "deepseek"
        )
      )
        return
      const modes = councilDeepSeekModes(role)
      deepSeekModesByWork.councilSeats[role] = { ...modes, [key]: !modes[key] }
    } else {
      const modes = deepSeekModes.value
      modes[key] = !modes[key]
    }
    try {
      localStorage.setItem(
        deepSeekModesKey,
        JSON.stringify(deepSeekModesByWork)
      )
    } catch {
      notice.value = "无法保存 DeepSeek 网页模式，本次仍可使用。"
    }
  }

  function councilDoubaoMode(role) {
    return doubaoModesByWork.councilSeats[role] ?? doubaoModesByWork.council
  }

  function councilQianwenSettings(role) {
    return qianwenModesByWork.councilSeats[role] ?? qianwenModesByWork.council
  }

  function setQianwenSetting(key, value, role) {
    if (working.value || opening.value) return
    const valid = {
      model: ["Qwen-快速", "Qwen3.7-Max"],
      conversationMode: ["quick", "qwen-go"],
      thinkingResearch: [true, false],
      toolMode: [
        "none",
        "qwen-go-work",
        "video",
        "ppt",
        "image",
        "code",
        "translate",
        "writing",
        "meeting",
        "gaokao",
        "audio-video"
      ]
    }
    if (!Object.hasOwn(valid, key) || !valid[key].includes(value)) return
    if (role) {
      if (
        mode.value !== "council" ||
        !scopeMembers.value.some(
          (member) => member.role === role && member.provider === "qianwen"
        )
      )
        return
      qianwenModesByWork.councilSeats[role] = {
        ...councilQianwenSettings(role),
        [key]: value
      }
    } else {
      qianwenModesByWork[mode.value][key] = value
    }
    try {
      localStorage.setItem(qianwenModesKey, JSON.stringify(qianwenModesByWork))
    } catch {
      notice.value = "无法保存千问网页模式，本次仍可使用。"
    }
  }

  function setDoubaoMode(value, role) {
    if (working.value || opening.value || !["quick", "expert"].includes(value))
      return
    if (role) {
      if (
        mode.value !== "council" ||
        !scopeMembers.value.some(
          (member) => member.role === role && member.provider === "doubao"
        )
      )
        return
      doubaoModesByWork.councilSeats[role] = value
    } else {
      doubaoModesByWork[mode.value] = value
    }
    try {
      localStorage.setItem(doubaoModesKey, JSON.stringify(doubaoModesByWork))
    } catch {
      notice.value = "无法保存豆包网页模式，本次仍可使用。"
    }
  }

  async function openModels(members, trackSeats = true) {
    if (opening.value || !connected.value) return
    const work = currentWork.value
    const profileId = profile.value
    if (trackSeats && work.council && work.council.profile !== profileId) {
      notice.value = "请连接本次议事所用的 Chrome 配置后打开会话。"
      return
    }
    opening.value = true
    notice.value = ""
    const reserved = new Map(
      scopeMembers.value.map((member) => [
        member.id,
        memberTab(member.id, member.provider, member.binding)
      ])
    )
    try {
      // 同一模型担任不同官职时，每个席位打开独立标签页。
      for (const member of members) {
        const { tabId, session } = await browser("web-open", {
          ...member.binding,
          profile: profileId,
          provider: member.provider,
          ...(member.binding && {
            recordId: work.activeId,
            mode: work.mode,
            role: member.role,
            councilProtocol: 3
          }),
          tabId: trackSeats ? reserved.get(member.id) : undefined,
          excludeTabIds: trackSeats
            ? [...reserved]
                .filter(([id, tab]) => id !== member.id && tab)
                .map(([, tab]) => tab)
            : []
        })
        if (trackSeats) {
          reserved.set(member.id, tabId)
          openedTabs.set(member.id, { provider: member.provider, tabId })
        }
        if (session && member.binding && work.council) {
          const seat = work.council.members.find(
            ({ role, provider }) =>
              role === member.role && provider === member.provider
          )
          if (seat) {
            seat.binding = session
            saveHistory(work)
          }
        }
      }
      await refresh()
    } catch (error) {
      if (presetDraft.value) presetError.value = String(error?.message || error)
      else notice.value = String(error?.message || error)
    } finally {
      opening.value = false
    }
  }

  function resetWork(work) {
    // 史馆可重置当前议题，保留另一工作模式的会话。
    if (
      work.council &&
      !presets.value.some((item) => item.id === work.presetId)
    ) {
      work.presetId = defaultPresetId
    }
    Object.assign(work, createWorkState(work.mode, work.presetId))
  }

  function newSession() {
    resetWork(currentWork.value)
    if (!historyOpen.value) void nextTick(() => composer.value?.focus())
  }

  function selectSession(item) {
    activeId.value = item.id
    turns.value = item.council ? [] : JSON.parse(JSON.stringify(item.turns))
    council.value = item.council
      ? JSON.parse(JSON.stringify(item.council))
      : null
    consultationReferences.value = ""
    decisionNote.value = ""
    comparisonId.value = ""
    question.value = ""
    followup.value = null
    notice.value = ""
    if (council.value) {
      presetId.value = council.value.presetId
      choosePreset()
      for (const message of council.value.messages) {
        if (message.status !== "running") continue
        message.status = "interrupted"
        message.error = "上次网页请求已中断。"
      }
    } else {
      workByMode.consultation.selected = null
    }
  }

  function saveHistory(work = currentWork.value) {
    const { activeId: id, turns, council, mode } = work
    if (id === deletingCouncilId.value || (!turns.length && !council)) return
    const previous = records.value.find((item) => item.id === id)
    const previousVersion = previous?.storageVersion || 0
    const updatedAt = Date.now()
    const current = JSON.parse(
      JSON.stringify(
        council
          ? {
              id,
              council: {
                profile: council.profile,
                presetId: council.presetId,
                members: council.members,
                messages: council.messages,
                ruling: council.ruling
              },
              updatedAt,
              storageVersion: previousVersion + 1
            }
          : {
              id,
              title: turns[0].question.slice(0, 48),
              mode,
              turns: turns.slice(-20),
              lastMessageAt: turns.at(-1).lastMessageAt,
              updatedAt
            }
      )
    )
    let consultationCount = 0
    const retained = [
      current,
      ...records.value.filter((item) => item.id !== id)
    ].filter((item) => item.council || ++consultationCount <= 20)
    records.value = retained
    if (council) {
      void saveCouncilRecord(current, previousVersion).catch((error) => {
        if (!disposed && work.activeId === id) work.notice = error.message
      })
    } else {
      try {
        persistConsultationHistory(retained)
      } catch {
        work.notice = "本地记录保存失败，本次议事仍可在页面查看。"
      }
    }
  }

  function persistConsultationHistory(items) {
    localStorage.setItem(
      historyKey,
      JSON.stringify(items.filter((item) => !item.council))
    )
  }

  function canDeleteCouncilHistory(item) {
    return (
      Boolean(item.council) &&
      !deletingCouncilId.value &&
      (workingMode.value !== "council" ||
        item.id !== workByMode.council.activeId)
    )
  }

  async function deleteCouncilHistory(id) {
    const item = records.value.find((record) => record.id === id)
    if (!item || !canDeleteCouncilHistory(item)) return
    deletingCouncilId.value = id
    try {
      await deleteCouncilRecord(id, item.storageVersion)
      records.value = records.value.filter((record) => record.id !== id)
      const work = workByMode.council
      if (work.activeId === id) resetWork(work)
    } finally {
      deletingCouncilId.value = ""
    }
  }

  function deleteConsultation(id) {
    const retained = records.value.filter(
      (item) => item.council || item.id !== id
    )
    try {
      persistConsultationHistory(retained)
      records.value = retained
      historyError.value = ""
      if (activeId.value === id) newSession()
    } catch {
      historyError.value = "无法删除本地策问记录。"
    }
  }

  function choosePreset() {
    draftCouncilModels.value = {}
    followup.value = null
    states.value = {}
    openedTabs.clear()
    void refresh()
  }

  function editPreset(id) {
    const existing = currentPresets.value.find((item) => item.id === id)
    const fromSnapshot = !existing && id && council.value?.presetId === id
    presetError.value = ""
    presetDraft.value = {
      id: existing?.id || "",
      name:
        existing?.name ||
        (fromSnapshot
          ? id === defaultPresetId
            ? "默认组副本"
            : "本次组合副本"
          : ""),
      members: (
        existing?.members ||
        (fromSnapshot ? council.value.members : null) ||
        councilRoles.slice(0, 5).map(({ id }) => ({ role: id, provider: "" }))
      ).map((member) => ({ ...member }))
    }
    void refresh()
  }

  function persistPresets(next) {
    try {
      localStorage.setItem(presetsKey, JSON.stringify(next))
      presets.value = next
      presetDraft.value = null
      return true
    } catch {
      presetError.value = "无法保存本地组合。"
      return false
    }
  }

  async function savePreset() {
    const draft = presetDraft.value
    if (!draft?.name || savingPreset.value) return
    const members = draft.members.map(({ role, provider }) => ({
      role,
      provider
    }))
    if (
      !validCouncilRoster(members) ||
      members.some(
        (member) => !models.some((model) => model.id === member.provider)
      )
    ) {
      presetError.value =
        "请为 3–9 个不同职位绑定模型，并保留中书令、侍中、尚书令。"
      return
    }
    const previous = currentPresets.value.find((item) => item.id === draft.id)
    // 保存前只复核新绑定，已有离线席位仍可被编辑或移除。
    const changed = members
      .filter(
        (member) =>
          !previous?.members.some(
            (item) =>
              item.role === member.role && item.provider === member.provider
          )
      )
      .map((member) => member.provider)
    const changedProviders = [...new Set(changed)]
    if (changedProviders.length) {
      if (!connected.value) {
        presetError.value = "请连接智枢扩展后添加在线模型。"
        return
      }
      savingPreset.value = true
      try {
        const profileId = profile.value
        const availability = await fetchModelStates(profileId, changedProviders)
        if (
          draft !== presetDraft.value ||
          profileId !== profile.value ||
          disposed
        )
          return
        modelStates.value = { ...modelStates.value, ...availability }
        const offline = changedProviders.filter(
          (provider) => availability[provider] !== "ready"
        )
        if (offline.length) {
          presetError.value = `请先让这些模型就绪再保存：${offline.map(modelName).join("、")}。`
          return
        }
      } catch (error) {
        if (draft === presetDraft.value)
          presetError.value = String(error?.message || error)
        return
      } finally {
        savingPreset.value = false
      }
    }
    const item = {
      id: draft.id || crypto.randomUUID(),
      name: draft.name,
      members
    }
    if (
      persistPresets([
        item,
        ...presets.value.filter((existing) => existing.id !== item.id)
      ])
    ) {
      if (!council.value) {
        presetId.value = item.id
        choosePreset()
      }
    }
  }

  function deletePreset() {
    const id = presetDraft.value?.id
    if (!id || !persistPresets(presets.value.filter((item) => item.id !== id)))
      return
    if (connectionPresetId.value === id) connectionPresetId.value = ""
    if (presetId.value === id && !council.value) {
      presetId.value = defaultPresetId
      choosePreset()
    }
  }

  async function openAnswerSession(answer) {
    try {
      const work = currentWork.value
      const { session } = await browser("web-open", {
        ...answer.binding,
        profile: answer.binding.profile,
        provider: answer.provider,
        recordId: answer.binding.recordId ?? work.activeId,
        mode: "consultation"
      })
      if (session) {
        answer.binding = { ...session, profile: answer.binding.profile }
        saveHistory(work)
      }
    } catch (error) {
      notice.value = String(error?.message || error)
    }
  }

  function prepareFollowup(answer) {
    if (profile.value !== answer.binding.profile) {
      notice.value = "请切换到本任务使用的 Chrome 配置后追问。"
      return
    }
    if (!connected.value) return
    followup.value = followup.value?.id === answer.id ? null : answer
    notice.value = ""
    composer.value?.focus()
  }

  function cancelFollowup() {
    followup.value = null
    composer.value?.focus()
  }

  function sendOnEnter(event) {
    // 输入法确认候选词和 Shift+Enter 都交给输入框处理。
    if (event.shiftKey || event.isComposing || event.currentTarget.composing)
      return
    event.preventDefault()
    void sendQuestion()
  }

  async function sendQuestion() {
    if (!canSend.value) return
    const text = question.value
    if (mode.value === "council") {
      if (!deliberationAvailable.value) {
        notice.value = "请在 Chrome 中重新加载智枢扩展，再开始 V3 议事。"
        return
      }
      const session = council.value
      if (session) {
        // 补充内容追加到当前议题，继续使用已建立的会话。
        session.messages.push({
          id: String(session.messages.length + 1),
          senderId: "user",
          text,
          createdAt: Date.now(),
          status: "done"
        })
        question.value = ""
        saveHistory()
        await continueCouncil()
        return
      }
      const preset = activePreset.value
      if (!preset) return
      // 新议题使用当前圆桌名册，后续所有动作由中书令决定。
      const members = scopeMembers.value.map(({ role, provider }) => ({
        role,
        provider,
        binding: null
      }))
      council.value = {
        profile: profile.value,
        presetId: preset.id,
        members,
        messages: [
          {
            id: "1",
            senderId: "user",
            text,
            createdAt: Date.now(),
            status: "done",
            ...(consultationReferences.value
              ? { references: consultationReferences.value }
              : {})
          }
        ]
      }
      question.value = ""
      saveHistory()
      await continueCouncil()
      return
    }
    // 只携带勾选的回答节选，并保留本次问题及网页字数上限。
    const references = adoptedAnswers.value
      .filter((answer) => answer.carryNext)
      .map(
        (answer) =>
          `【${modelName(answer.provider)}】\n${answer.text.slice(0, 1200)}`
      )
      .join("\n\n")
    const referenceHeading = "\n\n以下为用户采纳的观点节选，仅作为参考：\n"
    const referenceSpace = 24000 - text.length - referenceHeading.length
    const prompt =
      references && referenceSpace > 0
        ? text + referenceHeading + references.slice(0, referenceSpace)
        : text
    // 同一记录内，普通咨询也按模型续用已绑定的网页会话。
    const bindings = new Map()
    for (const turn of turns.value) {
      for (const answer of turn.answers) {
        if (
          answer.binding?.profile === profile.value &&
          answer.binding?.pathname
        )
          bindings.set(answer.provider, answer.binding)
      }
    }
    const messages = followup.value
      ? [
          {
            provider: followup.value.provider,
            text: prompt,
            binding: followup.value.binding
          }
        ]
      : selected.value.map((provider) => ({
          provider,
          text: prompt,
          binding: bindings.get(provider)
        }))
    const work = currentWork.value
    work.notice = ""
    if (!followup.value) {
      // 记录本次实际发送的人员，追问沿用原网页会话。
      lastConsultationSelection.value = messages.map(({ provider }) => provider)
      work.selected = null
      try {
        localStorage.setItem(
          consultationSelectionKey,
          JSON.stringify(lastConsultationSelection.value)
        )
      } catch {
        work.notice = "无法保存本次选择的学士。"
      }
    }
    workingMode.value = work.mode
    question.value = ""
    followup.value = null
    try {
      await runRound(work, text, messages)
    } finally {
      finishRound(work)
    }
  }

  async function runRound(
    work,
    title,
    messages,
    deliberationMessage,
    onProgress
  ) {
    const profileId = profile.value
    const taskId = deliberationMessage
      ? work.activeId
      : messages[0]?.binding?.taskId || crypto.randomUUID()
    let councilBinding
    const answers = deliberationMessage
      ? [deliberationMessage]
      : messages.map(({ provider, binding }) => ({
          id: crypto.randomUUID(),
          provider,
          text: "",
          error: "",
          status: "running",
          binding: binding ? { ...binding } : null
        }))
    if (!deliberationMessage) {
      work.turns.push({
        id: crypto.randomUUID(),
        question: title,
        answers,
        lastMessageAt: Date.now()
      })
    }
    const turn = deliberationMessage ? null : work.turns.at(-1)
    await Promise.all(
      (turn?.answers || answers).map(async (answer, index) => {
        const requestId = deliberationMessage ? crypto.randomUUID() : answer.id
        activeRequests.set(requestId, {
          answer,
          profile: profileId,
          turn,
          work,
          onProgress
        })
        try {
          const { role, provider, binding } = messages[index]
          const memberId = role || provider
          const result = await browser("web-send", {
            ...binding,
            profile: profileId,
            mode: work.mode,
            role,
            taskId,
            recordId: work.activeId,
            startNew: !binding,
            tabId: memberTab(memberId, provider, binding),
            provider,
            requestId,
            ...(deliberationMessage ? { councilProtocol: 3 } : {}),
            // 后台议事按发起任务的工作模式取值。
            ...(provider === "deepseek"
              ? {
                  deepSeekModes: {
                    ...(work.mode === "council"
                      ? councilDeepSeekModes(role)
                      : deepSeekModesByWork.consultation)
                  }
                }
              : {}),
            ...(provider === "doubao"
              ? {
                  doubaoMode:
                    work.mode === "council"
                      ? councilDoubaoMode(role)
                      : doubaoModesByWork.consultation
                }
              : {}),
            ...(provider === "qianwen"
              ? {
                  qianwenSettings: {
                    ...(work.mode === "council"
                      ? councilQianwenSettings(role)
                      : qianwenModesByWork.consultation)
                  }
                }
              : {}),
            text: messages[index].text
          })
          if (!deliberationMessage && result.responseState)
            answer.completionStatus = result.responseState
          if (!deliberationMessage && result.recoveryState)
            answer.recoveryStatus = result.recoveryState
          if (!deliberationMessage && result.diagnostics)
            answer.diagnostics = result.diagnostics
          if (
            result.responseState === "turn_unconfirmed" ||
            result.responseState === "body_unavailable"
          ) {
            answer.status = "error"
            answer.error =
              result.responseState === "turn_unconfirmed"
                ? "暂未确认本轮用户消息，请在网页核对。"
                : "已确认本轮发送，但网页正文暂不可读取。"
            return
          }
          if (!result.session?.sessionId)
            throw new Error("网页未返回任务会话，请重新加载智枢扩展")
          if (deliberationMessage) councilBinding = result.session
          else answer.binding = { ...result.session, profile: profileId }
          if (!answer.action) answer.text = result.text
          if (!deliberationMessage && result.stopped === true)
            answer.stopped = true
          if (
            !deliberationMessage &&
            typeof result.thinking === "string" &&
            result.thinking
          )
            answer.thinking = result.thinking
          if (turn && answer.text) turn.lastMessageAt = Date.now()
          if (result.completionUnconfirmed) {
            answer.status = "unconfirmed"
            answer.error =
              result.completionError ||
              "完成未确认，已保留最近一次读取的正文，请在网页核对。"
            return
          }
          answer.status = "done"
          if (result.truncated) {
            answer.error = "本地显示已截断，完整回答可在网页查看。"
            if (deliberationMessage) answer.status = "unconfirmed"
          }
        } catch (error) {
          answer.status = "error"
          if (answer.completionStatus === "in_progress")
            answer.completionStatus = "completion_unconfirmed"
          answer.error = String(error?.message || error)
        } finally {
          activeRequests.delete(requestId)
        }
      })
    )
    return councilBinding
  }

  function finishRound(work) {
    clearTimeout(responseSaveTimers.get(work))
    responseSaveTimers.delete(work)
    workingMode.value = ""
    saveHistory(work)
    if (!disposed) void refresh()
  }

  async function continueCouncil() {
    const work = workByMode.council
    const session = work.council
    if (
      disposed ||
      !session ||
      work.activeId === deletingCouncilId.value ||
      working.value ||
      councilTaskStatus(session)
    )
      return
    if (!deliberationAvailable.value) {
      work.notice = "请在 Chrome 中重新加载智枢扩展，再继续议事。"
      return
    }
    if (!connected.value || profile.value !== session.profile) {
      work.notice = "请连接本次议事所用的 Chrome 配置后继续。"
      return
    }
    session.paused = false
    workingMode.value = work.mode
    work.notice = ""
    try {
      await runDeliberation(session, {
        save: () => saveHistory(work),
        available: () =>
          !disposed && connected.value && profile.value === session.profile,
        send: async (member, message, text, onProgress) => {
          if (!connected.value || profile.value !== session.profile) {
            message.status = "error"
            message.error = "网页 AI 连接已断开。"
            return
          }
          const binding = await runRound(
            work,
            "",
            [{ ...member, text }],
            message,
            onProgress
          )
          if (binding) member.binding = binding
          if (session.paused && message.status !== "done")
            message.status = "interrupted"
          message.completedAt = Date.now()
          saveHistory(work)
        }
      })
    } catch (error) {
      work.notice = String(error?.message || error)
    } finally {
      finishRound(work)
    }
  }

  function ruleCouncil(verdict) {
    const session = council.value
    if (
      working.value ||
      !awaitingDecision.value ||
      !["revise", "approved", "rejected"].includes(verdict)
    )
      return
    const note = decisionNote.value
    if (verdict === "revise") {
      session.messages.push({
        id: String(session.messages.length + 1),
        senderId: "user",
        text: note || "用户退回复议，请重新审视议决。",
        createdAt: Date.now(),
        status: "done",
        contextRefs: [session.messages.at(-1).id]
      })
    } else {
      session.ruling = { verdict, at: Date.now(), ...(note ? { note } : {}) }
    }
    decisionNote.value = ""
    saveHistory()
    if (verdict === "revise") void continueCouncil()
  }

  async function stopAnswer(answer, requestId = answer.id) {
    try {
      await browser("web-stop", {
        profile: activeRequests.get(requestId)?.profile || profile.value,
        requestId
      })
    } catch (error) {
      if (!disposed) notice.value = String(error?.message || error)
    }
  }

  function stopAll() {
    // 停止等待也停止自动推进，即使最后一份回复恰好同时到达。
    if (workingMode.value === "council")
      workByMode.council.council.paused = true
    for (const [requestId, { answer }] of activeRequests)
      void stopAnswer(answer, requestId)
  }

  async function copyAnswer(text) {
    try {
      await navigator.clipboard.writeText(text)
    } catch {
      notice.value = "无法访问剪贴板，可手动选中回答复制。"
    }
  }

  watch(profile, () => {
    modelStates.value = {}
    modelLoginStates.value = {}
    deliberationAvailable.value = false
    connectionProviders.value = []
    choosePreset()
  })

  onMounted(async () => {
    try {
      const savedRecords = JSON.parse(localStorage.getItem(historyKey) || "[]")
      const savedPresets = JSON.parse(localStorage.getItem(presetsKey) || "[]")
      if (Array.isArray(savedRecords))
        records.value = savedRecords.filter((item) => !item.council)
      if (Array.isArray(savedPresets)) presets.value = savedPresets
      const savedModes = JSON.parse(
        localStorage.getItem(deepSeekModesKey) || "null"
      )
      for (const workMode of ["consultation", "council"]) {
        const modes = deepSeekModesByWork[workMode]
        const saved = savedModes?.[workMode]
        if (typeof saved?.deepThinking === "boolean")
          modes.deepThinking = saved.deepThinking
        if (typeof saved?.smartSearch === "boolean")
          modes.smartSearch = saved.smartSearch
      }
      for (const { id } of councilRoles) {
        const saved = savedModes?.councilSeats?.[id]
        if (
          typeof saved?.deepThinking === "boolean" &&
          typeof saved?.smartSearch === "boolean"
        )
          deepSeekModesByWork.councilSeats[id] = {
            deepThinking: saved.deepThinking,
            smartSearch: saved.smartSearch
          }
      }
      const savedDoubaoModes = JSON.parse(
        localStorage.getItem(doubaoModesKey) || "null"
      )
      for (const workMode of ["consultation", "council"]) {
        if (["quick", "expert"].includes(savedDoubaoModes?.[workMode]))
          doubaoModesByWork[workMode] = savedDoubaoModes[workMode]
      }
      for (const { id } of councilRoles) {
        const saved = savedDoubaoModes?.councilSeats?.[id]
        if (["quick", "expert"].includes(saved))
          doubaoModesByWork.councilSeats[id] = saved
      }
      const savedQianwenModes = JSON.parse(
        localStorage.getItem(qianwenModesKey) || "null"
      )
      const validQianwenSettings = (saved) => ({
        model: ["Qwen-快速", "Qwen3.7-Max"].includes(saved?.model)
          ? saved.model
          : "Qwen-快速",
        conversationMode: ["quick", "qwen-go"].includes(saved?.conversationMode)
          ? saved.conversationMode
          : "quick",
        thinkingResearch:
          typeof saved?.thinkingResearch === "boolean"
            ? saved.thinkingResearch
            : false,
        toolMode: [
          "none",
          "qwen-go-work",
          "video",
          "ppt",
          "image",
          "code",
          "translate",
          "writing",
          "meeting",
          "gaokao",
          "audio-video"
        ].includes(saved?.toolMode)
          ? saved.toolMode
          : "none"
      })
      for (const workMode of ["consultation", "council"])
        qianwenModesByWork[workMode] = validQianwenSettings(
          savedQianwenModes?.[workMode]
        )
      for (const { id } of councilRoles) {
        const saved = savedQianwenModes?.councilSeats?.[id]
        if (saved)
          qianwenModesByWork.councilSeats[id] = validQianwenSettings(saved)
      }
      const savedSelection = JSON.parse(
        localStorage.getItem(consultationSelectionKey) || "null"
      )
      if (Array.isArray(savedSelection)) {
        lastConsultationSelection.value = savedSelection
      } else {
        // 升级后可从已有策问记录恢复上次发送的人员。
        const latest = consultationRecords.value
          .filter((item) => item.turns?.length)
          .sort(
            (a, b) =>
              (b.lastMessageAt ?? b.updatedAt) -
              (a.lastMessageAt ?? a.updatedAt)
          )[0]
        if (latest)
          lastConsultationSelection.value = latest.turns
            .at(-1)
            .answers.map(({ provider }) => provider)
      }
    } catch {
      notice.value = "无法读取本地记录。"
    }
    void loadCouncilRecords()
      .then((saved) => {
        if (disposed) return
        const existingIds = new Set(records.value.map((item) => item.id))
        records.value = [
          ...records.value,
          ...saved.filter((item) => !existingIds.has(item.id))
        ].sort((a, b) => (b.updatedAt || 0) - (a.updatedAt || 0))
      })
      .catch(() => {
        if (!disposed) notice.value = "史馆读取失败，请重试打开智枢。"
      })
    try {
      unlisten = await subscribeReady(
        "zhishu:web-progress",
        ({ requestId, data }) => {
          const request = activeRequests.get(requestId)
          if (!request || !data) return
          const { answer, turn, work, onProgress } = request
          if (data.session?.conversationId) {
            if (work.council) {
              const seat = work.council.members.find(
                (member) => member.role === answer.senderId
              )
              if (seat) seat.binding = data.session
            } else {
              answer.binding = { ...data.session, profile: request.profile }
            }
            saveHistory(work)
          }
          // 提交证据独立于首段正文，卡片可区分等待提交和等待回复。
          if (data.submission) answer.submission = data.submission
          if (!work.council && data.recoveryState)
            answer.recoveryStatus = data.recoveryState
          if (!work.council && data.diagnostics)
            answer.diagnostics = data.diagnostics
          if (!work.council && data.responseState)
            answer.completionStatus = data.responseState
          if (
            !work.council &&
            typeof data.thinking === "string" &&
            data.thinking
          )
            answer.thinking = data.thinking
          // 完整调用已经交给议事循环后，不用网页快照覆盖已记录的任务正文。
          if (
            answer.action ||
            typeof data.text !== "string" ||
            answer.text === data.text
          )
            return
          const first = !answer.text
          answer.text = data.text
          onProgress?.(data.text)
          if (turn && data.text) turn.lastMessageAt = Date.now()
          if (!data.responseState) return
          // 首份正文立即进史馆，连续流式更新合并保存。
          if (first && !responseSaveTimers.has(work)) {
            saveHistory(work)
          } else if (!responseSaveTimers.has(work)) {
            responseSaveTimers.set(
              work,
              setTimeout(() => {
                responseSaveTimers.delete(work)
                saveHistory(work)
              }, 1000)
            )
          }
        }
      )
      if (disposed) {
        unlisten()
        return
      }
      void refresh()
      interval = setInterval(() => {
        if (
          (!working.value || page.value === "connections") &&
          !document.hidden
        )
          void refresh()
      }, 4500)
    } catch (error) {
      notice.value = String(error?.message || error)
    }
  })

  onBeforeUnmount(() => {
    disposed = true
    clearInterval(interval)
    for (const timer of responseSaveTimers.values()) clearTimeout(timer)
    responseSaveTimers.clear()
    unlisten?.()
    stopAll()
  })

  // 跨页面共享浏览器连接、议题转呈和议事进度。
  return reactive({
    activeId,
    activePage,
    activePreset,
    adoptedAnswers,
    answerColumns,
    archiveFilter,
    archiveRecords,
    awaitingDecision,
    canDeleteCouncilHistory,
    canSend,
    canOpenWorkRecord,
    canSwitchCouncilModel,
    cancelFollowup,
    changeCouncilModel,
    choosePreset,
    comparedTurn,
    comparisonId,
    composingProviders,
    connectProfile,
    connected,
    connectionPresetId,
    connectionProviders,
    consultationRecords,
    continueCouncil,
    copyAnswer,
    council,
    councilRecordCount,
    councilSeatCount,
    councilWorking,
    currentPresets,
    decisionNote,
    defaultPresetId,
    deepSeekModes,
    councilDeepSeekModes,
    toggleDeepSeekMode,
    doubaoMode,
    councilDoubaoMode,
    setDoubaoMode,
    qianwenSettings,
    councilQianwenSettings,
    setQianwenSetting,
    deleteConsultation,
    deleteCouncilHistory,
    deletePreset,
    roundDetails,
    draftQuestion,
    editPreset,
    emptyMessage,
    followup,
    historyError,
    historyOpen,
    linking,
    memberStatus,
    mode,
    modelLoginLabel,
    modelLoginStates,
    modelStates,
    models,
    newSession,
    notice,
    onlineModelCount,
    openAnswerSession,
    openConnectionPages,
    openConnectionPreset,
    openConsultation,
    openModelPage,
    openModels,
    openWorkRecord,
    openWorkspacePage,
    opening,
    page,
    pages,
    prepareFollowup,
    presentConsultation,
    presetDraft,
    presetError,
    presetId,
    profile,
    profiles,
    question,
    readyModels,
    refresh,
    refreshing,
    ruleCouncil,
    savePreset,
    savingPreset,
    scopeMembers,
    selected,
    sendOnEnter,
    sendQuestion,
    setComposer,
    stopAll,
    stopAnswer,
    toggleAdoption,
    toggleCarry,
    turns,
    usingDefaultPreset,
    visibleTurns,
    working
  })
}
