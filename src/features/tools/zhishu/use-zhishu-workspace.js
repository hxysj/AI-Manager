import {
  computed,
  nextTick,
  onBeforeUnmount,
  onMounted,
  reactive,
  ref,
  toRefs,
  watch
} from "vue"
import { invoke } from "@tauri-apps/api/core"
import { subscribeReady } from "@/api/request"
import {
  advanceCouncil,
  assignDuties,
  councilArtifactText,
  councilMessages,
  councilRoles,
  councilSteps,
  councilVersion,
  memberName,
  readCouncilArtifact,
  restoreCouncilFraming,
  validCouncilRoster
} from "./council"
import {
  deleteCouncilRecord,
  loadCouncilRecords,
  saveCouncilRecord
} from "./council-records"
import { modelName, models, statusLabel } from "./models"

const councilActivityLabels = {
  framing: "讲解中",
  memorial: "奏议中",
  conference: "讨论中",
  factcheck: "核查中",
  deliberation: "汇总中",
  review: "审核中",
  planning: "拟策中",
  decision: "成文中",
  execution: "执行中",
  archive: "复核中"
}

function createWorkState(mode, presetId) {
  // 两个工作模式分别保留草稿、历史记录和当前议题。
  return reactive({
    mode,
    presetId,
    activeId: crypto.randomUUID(),
    selected: [],
    comparisonId: "",
    transcriptFilter: "all",
    transcriptStage: "current",
    selectedOfficerId: "",
    council: null,
    draftCouncilModels: {},
    consultationReferences: "",
    decisionNote: "",
    executionNotes: {},
    turns: [],
    question: "",
    followup: null,
    notice: ""
  })
}

function createCouncilView(work, { members, duties, memberStatus, isRunning }) {
  // 圆桌和奏议筛选共用数据结构，只有实时议事使用连接和发言状态。
  const officerSeats = computed(() => {
    const { council, turns } = work.value
    const round = isRunning?.() ? turns.at(-1) : undefined
    const speaking = new Set(
      round?.answers
        .filter((answer) => answer.status === "running")
        .map((answer) => answer.role)
    )
    const activity = councilActivityLabels[round?.stage] || "处理中"
    return members.value.map((member) => {
      const isSpeaking = speaking.has(member.role)
      return {
        ...member,
        name: memberName(
          member.role,
          council ? council.protocol || 1 : councilVersion
        ),
        model: modelName(member.provider),
        status: memberStatus ? statusLabel(memberStatus(member)) : "历史记录",
        speaking: isSpeaking,
        activity: isSpeaking ? activity : "空闲中",
        duties: duties.value.filter((duty) => duty.owner === member.role)
      }
    })
  })
  const currentOfficer = computed(
    () =>
      officerSeats.value.find(
        (seat) => seat.id === work.value.selectedOfficerId
      ) || officerSeats.value[0]
  )
  const currentCouncilStage = computed(() => {
    const session = work.value.council
    if (session?.stage === "archived")
      return session.ruling?.verdict === "rejected" ? "approval" : "archive"
    return session?.stage || "decree"
  })
  const viewedCouncilStage = computed(() =>
    work.value.transcriptStage === "current"
      ? currentCouncilStage.value
      : work.value.transcriptStage
  )
  const visibleTurns = computed(() => {
    const { mode, turns, transcriptFilter } = work.value
    if (mode !== "council") return turns
    const stageTurns = turns.filter(
      (turn) => turn.stage === viewedCouncilStage.value
    )
    if (transcriptFilter === "all") return stageTurns
    return stageTurns.flatMap((turn) => {
      const answers = turn.answers.filter(
        (answer) => answer.role === currentOfficer.value?.role
      )
      return answers.length ? [{ ...turn, answers }] : []
    })
  })
  return {
    officerSeats,
    currentOfficer,
    currentCouncilStage,
    viewedCouncilStage,
    visibleTurns
  }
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
      group: "档案与执行",
      icon: "▣"
    },
    {
      id: "execution",
      label: "尚书执行台",
      icon: "☷"
    }
  ]
  const historyKey = "zhishu:web-consultations"
  const presetsKey = "zhishu:web-presets"
  const defaultPresetId = "__default__"
  const extensionUpdateNotice =
    "Chrome 正在运行旧版智枢扩展，请在 chrome://extensions 重新加载智枢 1.3.0。"
  const profiles = ref([])
  const onlineProfiles = ref([])
  const profile = ref("")
  const states = ref({})
  const modelStates = ref({})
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
  const currentWork = computed(() => workByMode[mode.value])
  // 页面读写当前模式，异步任务保留启动时的会话状态。
  const workField = (key) =>
    computed({
      get: () => currentWork.value[key],
      set: (value) => {
        currentWork.value[key] = value
      }
    })
  const selected = workField("selected")
  const activeId = workField("activeId")
  const answerColumns = ref(3)
  const comparisonId = workField("comparisonId")
  const detailTurn = ref(null)
  const archiveFilter = ref("council")
  const transcriptFilter = workField("transcriptFilter")
  const transcriptStage = workField("transcriptStage")
  const selectedOfficerId = workField("selectedOfficerId")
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
  const executionNotes = workField("executionNotes")
  const turns = workField("turns")
  const question = workField("question")
  const followup = workField("followup")
  const composer = ref(null)
  const notice = workField("notice")
  const refreshing = ref(false)
  const linking = ref(false)
  const workingMode = ref("")
  const working = computed(() => Boolean(workingMode.value))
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
    records.value.filter(
      (item) =>
        (item.mode || (item.council ? "council" : "consultation")) ===
        archiveFilter.value
    )
  )
  const executionRecords = computed(() =>
    records.value.filter((item) => item.council?.ruling?.verdict === "approved")
  )
  const pendingExecutionCount = computed(
    () =>
      executionRecords.value.filter(
        (item) => item.council.stage === "execution"
      ).length
  )
  const currentPresets = computed(() =>
    presets.value.filter((item) => item.mode === mode.value)
  )
  const usingDefaultPreset = computed(() => presetId.value === defaultPresetId)
  const activePreset = computed(() => {
    if (!usingDefaultPreset.value)
      return currentPresets.value.find((item) => item.id === presetId.value)
    const providers = readyModels.value.map((model) => model.id)
    const members = providers.length
      ? councilRoles
          .slice(0, Math.max(3, providers.length))
          .map(({ id }, index) => ({
            role: id,
            provider: providers[index % providers.length]
          }))
      : []
    return { id: defaultPresetId, version: 0, providers, members }
  })
  const scopeMembers = computed(() => {
    if (mode.value === "council") {
      return (council.value?.members || activePreset.value?.members || []).map(
        (member) => ({
          ...member,
          id: member.role,
          provider: council.value
            ? member.provider
            : (draftCouncilModels.value[member.role] ?? member.provider)
        })
      )
    }
    return (activePreset.value?.providers || []).map((provider) => ({
      id: provider,
      provider
    }))
  })
  const councilSeatCount = computed(() =>
    mode.value === "council" ? scopeMembers.value.length : 0
  )
  const councilRecordCount = computed(
    () =>
      records.value.filter((item) => item.council?.stage === "archived").length
  )
  const rosterDuties = computed(() =>
    council.value
      ? council.value.duties || []
      : assignDuties(scopeMembers.value)
  )
  const {
    officerSeats,
    currentOfficer,
    currentCouncilStage,
    viewedCouncilStage,
    visibleTurns
  } = createCouncilView(currentWork, {
    members: scopeMembers,
    duties: rosterDuties,
    memberStatus,
    isRunning: () => workingMode.value === "council"
  })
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
  const councilReview = computed(() => council.value?.artifacts?.review?.critic)
  const activeStep = computed(() =>
    council.value?.stage === "archived"
      ? councilSteps.length
      : councilSteps.findIndex(([id]) => id === council.value?.stage)
  )
  const pendingRoster = computed(() => {
    const session = council.value
    if (!session?.paused) return null
    const preset = currentPresets.value.find(
      (item) => item.id === (session.pendingPresetId || session.presetId)
    )
    return preset &&
      (preset.id !== session.presetId ||
        preset.version > session.presetVersion) &&
      validCouncilRoster(preset.members)
      ? preset
      : null
  })
  const executionComplete = computed(() => {
    const session = workByMode.council.council
    return session?.ruling?.tasks.every((task) =>
      session.execution.results.some((result) => result.id === task.id)
    )
  })
  const selectedMembers = computed(() =>
    scopeMembers.value.filter((member) => selected.value.includes(member.id))
  )
  const readyMembers = computed(() =>
    selectedMembers.value.filter((member) => isModelReady(member.provider))
  )
  const canSwitchCouncilModel = computed(
    () =>
      connected.value &&
      !working.value &&
      !opening.value &&
      !linking.value &&
      (!council.value ||
        (council.value.protocol === councilVersion &&
          council.value.stage !== "archived"))
  )
  const canSend = computed(
    () =>
      connected.value &&
      !working.value &&
      !opening.value &&
      Boolean(question.value.trim()) &&
      (mode.value === "council"
        ? validCouncilRoster(scopeMembers.value) &&
          scopeMembers.value.every((member) => isModelReady(member.provider))
        : followup.value
          ? followup.value.binding.profile === profile.value
          : selectedMembers.value.length > 0 &&
            readyMembers.value.length === selectedMembers.value.length)
  )
  const emptyMessage = computed(() => {
    if (!connected.value) return "连接 Chrome，并打开你要使用的 AI 网页。"
    if (usingDefaultPreset.value && !readyModels.value.length)
      return "请在通政司打开并登录要使用的网页 AI。"
    if (mode.value === "council") return "输入待议事项，下旨立题。"
    return "输入问题，向勾选的模型发起咨询。"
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

    // 模型变更后，下一轮发送需要按新模型重新绑定该席位的网页。
    openedTabs.delete(role)
    delete states.value[role]
    selectedOfficerId.value = role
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
    if (!providers.length) return {}
    const result = await browser("web-status", {
      profile: profileId,
      availabilityOnly: true,
      members: providers.map((provider) => ({ id: provider, provider }))
    })
    if (
      result.some((item) => item.workspaceProtocol !== 2) ||
      (providers.includes("kimi") &&
        !result.some((item) => item.provider === "kimi"))
    ) {
      throw new Error(extensionUpdateNotice)
    }
    return Object.fromEntries(
      result.map((item) => [item.provider, item.status])
    )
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
    const recordMode = item.mode || (item.council ? "council" : "consultation")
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
    openWorkspacePage(item.mode || (item.council ? "council" : "consultation"))
    // 打开正在运行的记录时回到实时页面，避免用旧快照覆盖任务。
    if (workingMode.value !== mode.value) selectSession(item)
  }

  function createCouncilRecordView(record) {
    // 弹框只持有查看状态，议题本身直接读取史馆快照。
    const work = ref({
      mode: "council",
      council: computed(() => record.value?.council || null),
      turns: computed(() => record.value?.turns || []),
      question: computed(() => record.value?.title || ""),
      transcriptStage: "current",
      transcriptFilter: "all",
      selectedOfficerId: ""
    })
    const view = createCouncilView(work, {
      members: computed(() =>
        (work.value.council?.members || []).map((member) => ({
          ...member,
          id: member.role
        }))
      ),
      duties: computed(() => work.value.council?.duties || [])
    })
    watch(
      () => record.value?.id,
      () => {
        work.value.transcriptStage = "current"
        work.value.transcriptFilter = "all"
        work.value.selectedOfficerId = ""
      }
    )
    return reactive({
      ...toRefs(work.value),
      ...view,
      readyModels: [],
      copyAnswer,
      detailTurn
    })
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

  function executionTaskStatus(item, task) {
    const result = item.council.execution.results.find(
      (record) => record.id === task.id
    )
    if (!result) return "待执行"
    return result.status === "skipped" ? "已跳过" : "已登记"
  }

  function openConnectionPages(providers) {
    // 通政司按网站打开页面，同一模型分给多个席位时只连接一次。
    return openModels(
      [...new Set(providers)].map((provider) => ({ id: provider, provider })),
      false
    )
  }

  function openConnectionPreset() {
    const preset = presets.value.find(
      (item) => item.id === connectionPresetId.value
    )
    const providers =
      preset.mode === "council"
        ? preset.members.map((member) => member.provider)
        : preset.providers
    return openConnectionPages(providers)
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
        selected.value = []
        return
      }
      const current = profile.value
      const members = scopeMembers.value
      const providers = provider
        ? [provider]
        : presetDraft.value ||
            page.value === "connections" ||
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
      Object.assign(modelStates.value, availability)
      if (providers.length && notice.value.endsWith(extensionUpdateNotice))
        notice.value = ""
      if (members === scopeMembers.value) {
        states.value = Object.fromEntries(
          result.map((item) => [item.memberId, item])
        )
        selected.value = selectedMembers.value
          .filter((member) => isModelReady(member.provider))
          .map((member) => member.id)
      }
    } catch (error) {
      if (!disposed) {
        modelStates.value = {}
        states.value = {}
        selected.value = []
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

  async function openModels(members, trackSeats = true) {
    if (opening.value || !connected.value) return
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
        const { tabId } = await browser("web-open", {
          profile: profile.value,
          provider: member.provider,
          sessionId: member.binding?.sessionId,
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
      !presets.value.some(
        (item) => item.mode === work.mode && item.id === work.presetId
      )
    ) {
      work.presetId = defaultPresetId
    }
    Object.assign(work, createWorkState(work.mode, work.presetId))
    if (work.presetId === defaultPresetId)
      work.selected = readyModels.value.map((model) => model.id)
  }

  function newSession() {
    resetWork(currentWork.value)
    if (!historyOpen.value) void nextTick(() => composer.value?.focus())
  }

  function selectSession(item) {
    activeId.value = item.id
    turns.value = JSON.parse(JSON.stringify(item.turns))
    council.value = item.council
      ? JSON.parse(JSON.stringify(item.council))
      : null
    consultationReferences.value = ""
    decisionNote.value = ""
    executionNotes.value = {}
    selectedOfficerId.value = ""
    transcriptFilter.value = "all"
    transcriptStage.value = "current"
    comparisonId.value = ""
    if (council.value) {
      presetId.value = council.value.presetId
      choosePreset()
    } else {
      presetId.value = currentPresets.value.some(
        (preset) => preset.id === item.presetId
      )
        ? item.presetId
        : defaultPresetId
      choosePreset()
    }
    question.value = ""
    followup.value = null
    notice.value = ""
    if (council.value?.protocol === councilVersion)
      restoreCouncilFraming(council.value, turns.value)
  }

  function saveHistory(work = currentWork.value) {
    const { activeId: id, turns, council, mode, presetId } = work
    if (id === deletingCouncilId.value || (!turns.length && !council)) return
    const title = (council?.issue || turns[0].question).slice(0, 48)
    const previous = records.value.find((item) => item.id === id)
    const previousVersion = previous?.storageVersion || 0
    const current = JSON.parse(
      JSON.stringify({
        id,
        title,
        mode,
        presetId,
        turns: council ? turns : turns.slice(-20),
        council,
        lastMessageAt: council
          ? undefined
          : (turns.at(-1)?.lastMessageAt ??
            previous?.lastMessageAt ??
            previous?.updatedAt),
        updatedAt: Date.now(),
        storageVersion: previousVersion + 1
      })
    )
    let consultationCount = 0
    const retained = [
      current,
      ...records.value.filter((item) => item.id !== id)
    ].filter((item) => item.council || ++consultationCount <= 20)
    records.value = retained
    if (current.council?.protocol === councilVersion) {
      void saveCouncilRecord(current, previousVersion).catch((error) => {
        if (!disposed && work.activeId === id)
          work.notice =
            error?.message || "史馆保存失败，本次议事仍可在页面查看。"
      })
      return
    }
    try {
      persistConsultationHistory(retained)
    } catch {
      work.notice = "本地记录保存失败，本次议事仍可在页面查看。"
    }
  }

  function persistConsultationHistory(items) {
    localStorage.setItem(
      historyKey,
      JSON.stringify(
        items.filter((item) => item.council?.protocol !== councilVersion)
      )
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
      const storedInDatabase = item.council.protocol === councilVersion
      if (storedInDatabase) {
        await deleteCouncilRecord(id, item.storageVersion || 0)
      } else {
        // 旧版记录与咨询共用存储，只从最新保存的列表移除目标。
        const saved = JSON.parse(localStorage.getItem(historyKey) || "[]")
        persistConsultationHistory(saved.filter((record) => record.id !== id))
      }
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
    selected.value = usingDefaultPreset.value
      ? activePreset.value.providers.slice()
      : []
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
      ).map((member) => ({ ...member })),
      providers: existing?.providers?.slice() || []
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
    if (mode.value === "council") {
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
    } else if (!draft.providers.length) {
      presetError.value = "请至少选择一个模型。"
      return
    }
    const previous = currentPresets.value.find((item) => item.id === draft.id)
    // 保存前只复核新绑定，已有离线席位仍可被编辑或移除。
    const changed =
      mode.value === "council"
        ? members
            .filter(
              (member) =>
                !previous?.members.some(
                  (item) =>
                    item.role === member.role &&
                    item.provider === member.provider
                )
            )
            .map((member) => member.provider)
        : draft.providers.filter(
            (provider) => !previous?.providers.includes(provider)
          )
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
      version: (previous?.version || 0) + 1,
      mode: mode.value,
      ...(mode.value === "council"
        ? { members }
        : { providers: draft.providers.slice() })
    }
    if (
      persistPresets([
        item,
        ...presets.value.filter((existing) => existing.id !== item.id)
      ])
    ) {
      if (council.value?.paused) {
        if (council.value.presetId !== item.id) {
          council.value.pendingPresetId = item.id
          saveHistory()
        }
        notice.value = `组合第 ${item.version} 版已保存，确认应用后将重新立题。`
      } else {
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
    if (council.value?.pendingPresetId === id) {
      delete council.value.pendingPresetId
      saveHistory()
    }
    if (presetId.value === id && !council.value) {
      presetId.value = defaultPresetId
      choosePreset()
    }
  }

  async function openAnswerSession(answer) {
    try {
      await browser("web-open", {
        profile: answer.binding.profile,
        provider: answer.provider,
        sessionId: answer.binding.sessionId
      })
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
      const preset = activePreset.value
      if (!preset) return
      // 立题时保存圆桌上实际显示的官员与模型。
      const members = scopeMembers.value.map(({ role, provider }) => ({
        role,
        provider,
        binding: null
      }))
      const decree = {
        issue: text.trim(),
        goal: consultationReferences.value,
        constraints: ""
      }
      council.value = {
        protocol: councilVersion,
        issue: text,
        decree,
        taskId: crypto.randomUUID(),
        presetId: preset.id,
        presetVersion: preset.version,
        members,
        duties: assignDuties(members),
        stage: "framing",
        stageOutputs: {},
        artifacts: { decree },
        revisions: [],
        execution: { results: [] }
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
    const messages = followup.value
      ? [
          {
            provider: followup.value.provider,
            text: prompt,
            binding: followup.value.binding
          }
        ]
      : selectedMembers.value.map(({ provider }) => ({
          provider,
          text: prompt
        }))
    const work = currentWork.value
    work.notice = ""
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
    stage,
    taskId = messages[0]?.binding?.taskId || crypto.randomUUID()
  ) {
    const profileId = profile.value
    const answers = messages.map(({ provider, role, binding }) => ({
      id: crypto.randomUUID(),
      provider,
      role,
      text: "",
      error: "",
      status: "running",
      binding: binding ? { ...binding } : null
    }))
    work.turns.push({
      id: crypto.randomUUID(),
      question: title,
      stage,
      answers,
      lastMessageAt: Date.now()
    })
    const turn = work.turns.at(-1)
    await Promise.all(
      turn.answers.map(async (answer, index) => {
        activeRequests.set(answer.id, {
          answer,
          profile: profileId,
          turn,
          work,
          message: messages[index]
        })
        try {
          const memberId = answer.role || answer.provider
          const result = await browser("web-send", {
            ...answer.binding,
            profile: profileId,
            mode: work.mode,
            role: answer.role,
            taskId,
            startNew: !answer.binding,
            tabId: memberTab(memberId, answer.provider, answer.binding),
            provider: answer.provider,
            requestId: answer.id,
            text: messages[index].text
          })
          if (result.responseState)
            answer.completionStatus = result.responseState
          if (result.recoveryState) answer.recoveryStatus = result.recoveryState
          if (result.diagnostics) answer.diagnostics = result.diagnostics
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
          answer.binding = { ...result.session, profile: profileId }
          answer.text = result.text
          if (typeof result.thinking === "string" && result.thinking)
            answer.thinking = result.thinking
          if (answer.text) turn.lastMessageAt = Date.now()
          if (result.completionUnconfirmed) {
            answer.status = "unconfirmed"
            answer.error =
              "完成未确认，已保留最近一次读取的正文，请在网页核对。"
            return
          }
          answer.status = "done"
          if (result.truncated)
            answer.error = "本地显示已截断，完整回答可在网页查看。"
        } catch (error) {
          answer.status = "error"
          if (answer.completionStatus === "in_progress")
            answer.completionStatus = "completion_unconfirmed"
          answer.error = String(error?.message || error)
        } finally {
          activeRequests.delete(answer.id)
        }
      })
    )
    return turn.answers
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
      session?.protocol !== councilVersion ||
      work.activeId === deletingCouncilId.value ||
      session.paused ||
      working.value
    )
      return
    const roundProfile = profile.value
    workingMode.value = work.mode
    work.notice = ""
    try {
      // 整段议事跟随已启动的议题，切换侧栏不会改变推进的会话。
      while (!disposed && !session.paused) {
        if (session.stage === "execution" && executionComplete.value) {
          session.artifacts.execution = session.execution.results.slice()
          session.stage = "archive"
        }
        if (
          session.stage === "review" &&
          session.artifacts.review?.critic?.verdict === "revise"
        )
          return
        const scheduled = councilMessages(session)
        if (!scheduled.length) return

        const messages = scheduled.filter(
          (item) => !session.stageOutputs[item.role]
        )
        if (messages.length) {
          if (
            profile.value !== roundProfile ||
            messages.some(
              ({ binding }) => binding && binding.profile !== roundProfile
            )
          ) {
            work.notice = "请切换到本任务使用的 Chrome 配置后继续议事。"
            return
          }
          if (!connected.value) {
            work.notice = "网页 AI 连接已断开，连接后可继续议事。"
            return
          }
          const answers = await runRound(
            work,
            session.issue,
            messages,
            session.stage,
            session.taskId
          )
          for (const [index, answer] of answers.entries()) {
            if (answer.status !== "done" && answer.status !== "unconfirmed")
              continue
            const member = session.members.find(
              (item) => item.role === answer.role
            )
            member.binding = { ...answer.binding }
            try {
              session.stageOutputs[answer.role] = readCouncilArtifact(
                session,
                messages[index],
                answer.text
              )
              answer.document = councilArtifactText(
                session.stageOutputs[answer.role]
              )
              if (answer.completionStatus) answer.artifactStatus = "parsed"
            } catch (error) {
              answer.status = "error"
              if (answer.completionStatus) answer.artifactStatus = "invalid"
              answer.error = String(error?.message || error)
            }
          }
        }
        if (disposed || session.paused) return
        if (scheduled.some((item) => !session.stageOutputs[item.role])) {
          work.notice = "本环节有产物待提交。继续议事时将只联系待提交的官员。"
          return
        }
        advanceCouncil(session, scheduled[0].phase)
        if (session.stage === "archived") session.archivedAt = Date.now()
        saveHistory(work)
      }
    } catch (error) {
      work.notice = String(error?.message || error)
    } finally {
      finishRound(work)
    }
  }

  function pauseCouncil() {
    const session = council.value
    if (!session || working.value) return
    session.paused = true
    saveHistory()
  }

  function resumeCouncil(applyVersion) {
    const session = council.value
    if (!session?.paused || working.value) return
    if (applyVersion) {
      const preset = pendingRoster.value
      if (!preset) return
      session.revisions.push({
        reason: "调整官员组合",
        version: session.presetVersion,
        stage: session.stage,
        members: session.members,
        duties: session.duties,
        artifacts: session.artifacts,
        pending: session.stageOutputs
      })
      session.presetVersion = preset.version
      session.presetId = preset.id
      presetId.value = preset.id
      delete session.pendingPresetId
      session.members = preset.members.map((member) => ({
        ...member,
        binding: null
      }))
      session.duties = assignDuties(session.members)
      session.stage = "framing"
      session.stageOutputs = {}
      session.artifacts = { decree: session.decree }
    }
    session.paused = false
    saveHistory()
    void continueCouncil()
  }

  function returnDecision() {
    const session = council.value
    if (
      !session ||
      working.value ||
      !["approval", "review"].includes(session.stage)
    )
      return
    const { deliberation, reviewChecks, review, planning, decision } =
      session.artifacts
    session.revisions.push({
      reason: "退回修改",
      stage: session.stage,
      note: decisionNote.value,
      deliberation,
      reviewChecks,
      review,
      planning,
      decision
    })
    session.revisionNotes = {
      user: decisionNote.value,
      reviewer: review?.critic?.reason
    }
    for (const key of [
      "deliberation",
      "reviewChecks",
      "review",
      "planning",
      "decision"
    ])
      delete session.artifacts[key]
    session.stage = "deliberation"
    session.stageOutputs = {}
    decisionNote.value = ""
    saveHistory()
    void continueCouncil()
  }

  function approveDecision() {
    const session = council.value
    if (
      session?.stage !== "approval" ||
      councilReview.value?.verdict !== "pass" ||
      working.value
    )
      return
    session.ruling = {
      verdict: "approved",
      at: Date.now(),
      note: decisionNote.value,
      version: session.presetVersion,
      decision: session.artifacts.decision.chair,
      tasks: session.artifacts.planning.planner.tasks.map((task) => ({
        ...task
      }))
    }
    session.artifacts.approval = {
      verdict: session.ruling.verdict,
      at: session.ruling.at,
      note: session.ruling.note
    }
    session.stage = "execution"
    decisionNote.value = ""
    saveHistory()
    if (executionComplete.value) void continueCouncil()
  }

  function rejectDecision() {
    const session = council.value
    if (session?.stage !== "approval" || working.value) return
    session.ruling = {
      verdict: "rejected",
      at: Date.now(),
      note: decisionNote.value,
      decision: session.artifacts.decision.chair
    }
    session.artifacts.approval = session.ruling
    session.artifacts.archive = { reason: "用户驳回议决书，议事结束" }
    session.archivedAt = Date.now()
    session.stage = "archived"
    decisionNote.value = ""
    saveHistory()
  }

  async function executeCouncilTask(task) {
    const session = council.value
    if (
      session?.stage !== "execution" ||
      session.ruling?.verdict !== "approved" ||
      working.value ||
      !session.ruling.tasks.includes(task) ||
      session.execution.results.some((result) => result.id === task.id)
    )
      return
    if (task.kind === "external") {
      const delivery = executionNotes.value[task.id]?.trim()
      if (!delivery) return
      session.execution.results.push({
        id: task.id,
        status: "delivered",
        by: "user",
        at: Date.now(),
        delivery
      })
      saveHistory()
      if (executionComplete.value) void continueCouncil()
      return
    }
    session.execution.authorized ??= []
    session.execution.authorized.push({ id: task.id, at: Date.now() })
    session.execution.activeId = task.id
    await continueCouncil()
  }

  function skipCouncilTask(task) {
    const session = council.value
    if (
      session?.stage !== "execution" ||
      working.value ||
      session.execution.results.some((result) => result.id === task.id)
    )
      return
    session.execution.results.push({
      id: task.id,
      status: "skipped",
      by: "user",
      at: Date.now()
    })
    session.execution.activeId = null
    saveHistory()
    if (executionComplete.value) void continueCouncil()
  }

  function skipRemainingCouncilTasks() {
    const session = council.value
    if (session?.stage !== "execution" || working.value) return
    const recorded = new Set(
      session.execution.results.map((result) => result.id)
    )
    for (const task of session.ruling.tasks) {
      if (!recorded.has(task.id)) {
        session.execution.results.push({
          id: task.id,
          status: "skipped",
          by: "user",
          at: Date.now()
        })
      }
    }
    session.execution.activeId = null
    void continueCouncil()
  }

  async function stopAnswer(answer) {
    try {
      await browser("web-stop", {
        profile: activeRequests.get(answer.id)?.profile || profile.value,
        requestId: answer.id
      })
    } catch (error) {
      if (!disposed) notice.value = String(error?.message || error)
    }
  }

  function stopAll() {
    // 停止等待也停止自动推进，即使最后一份回复恰好同时到达。
    if (workingMode.value === "council")
      workByMode.council.council.paused = true
    for (const { answer } of activeRequests.values()) void stopAnswer(answer)
  }

  async function copyAnswer(text) {
    try {
      await navigator.clipboard.writeText(text)
    } catch {
      notice.value = "无法访问剪贴板，可手动选中回答复制。"
    }
  }

  watch(readyModels, (current, previous) => {
    const consultation = workByMode.consultation
    if (consultation.presetId !== defaultPresetId) return
    // 默认组选中刚就绪的模型，保留用户对仍在线模型的勾选选择。
    const previousIds = new Set(previous.map((model) => model.id))
    consultation.selected = current
      .filter(
        ({ id }) => consultation.selected.includes(id) || !previousIds.has(id)
      )
      .map(({ id }) => id)
  })

  watch(currentCouncilStage, (stage) => {
    if (transcriptStage.value === stage) transcriptStage.value = "current"
  })

  watch(profile, () => {
    modelStates.value = {}
    connectionProviders.value = []
    choosePreset()
  })

  onMounted(async () => {
    try {
      const savedRecords = JSON.parse(localStorage.getItem(historyKey) || "[]")
      const savedPresets = JSON.parse(localStorage.getItem(presetsKey) || "[]")
      if (Array.isArray(savedRecords)) records.value = savedRecords
      if (Array.isArray(savedPresets)) presets.value = savedPresets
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
          const { answer, turn, work, message } = request
          if (data.recoveryState) answer.recoveryStatus = data.recoveryState
          if (data.diagnostics) answer.diagnostics = data.diagnostics
          if (data.responseState) answer.completionStatus = data.responseState
          if (typeof data.text !== "string" || answer.text === data.text) return
          const first = !answer.text
          answer.text = data.text
          if (data.text) turn.lastMessageAt = Date.now()
          if (!data.responseState) return
          if (work.council && message.phase) {
            try {
              readCouncilArtifact(work.council, message, data.text)
              answer.artifactStatus = "parsed"
            } catch {
              answer.artifactStatus = "pending"
            }
          }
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
    activeStep,
    adoptedAnswers,
    answerColumns,
    approveDecision,
    archiveFilter,
    archiveRecords,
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
    councilReview,
    councilSeatCount,
    createCouncilRecordView,
    currentCouncilStage,
    currentOfficer,
    currentPresets,
    decisionNote,
    defaultPresetId,
    deleteConsultation,
    deleteCouncilHistory,
    deletePreset,
    detailTurn,
    draftQuestion,
    editPreset,
    emptyMessage,
    executeCouncilTask,
    executionComplete,
    executionNotes,
    executionRecords,
    executionTaskStatus,
    followup,
    historyError,
    historyOpen,
    isModelReady,
    linking,
    memberStatus,
    mode,
    modelStates,
    models,
    newSession,
    notice,
    officerSeats,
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
    pauseCouncil,
    pendingExecutionCount,
    pendingRoster,
    prepareFollowup,
    presentConsultation,
    presetDraft,
    presetError,
    presetId,
    presets,
    profile,
    profiles,
    question,
    readyModels,
    refresh,
    refreshing,
    rejectDecision,
    resumeCouncil,
    returnDecision,
    rosterDuties,
    savePreset,
    savingPreset,
    scopeMembers,
    selected,
    selectedOfficerId,
    sendOnEnter,
    sendQuestion,
    setComposer,
    skipCouncilTask,
    skipRemainingCouncilTasks,
    stopAll,
    stopAnswer,
    toggleAdoption,
    toggleCarry,
    transcriptFilter,
    transcriptStage,
    turns,
    viewedCouncilStage,
    usingDefaultPreset,
    visibleTurns,
    working
  })
}
