// NOVA 与 SIMO 共用模型目录，来源 ID 和模型名共同确定级联路径。
export function assistantModelGroups({
  providers = [],
  codexAccounts = [],
  runtimeModels = [],
  localModels = [],
  customModels = {},
  chatMenu = false
}) {
  return [
    {
      value: "local",
      label: "本地模型",
      names: localModels.map((model) => model.id)
    },
    ...providers
      .filter(
        (provider) => provider.enabled !== false && provider.enabled !== 0
      )
      .map((provider) => ({
        value: provider.id,
        label: provider.serviceManaged
          ? provider.name
          : `${provider.name} · ${provider.cli === "claude" ? "Claude" : "Codex"} Provider`,
        names: [
          provider.runtimeConfig?.mainModel,
          ...runtimeModels
            .filter((model) => model.providerId === provider.id)
            .map((model) => model.name || model.id)
        ]
      })),
    ...codexAccounts
      .filter((account) => account.disabled !== true)
      .map((account) => ({
        value: `account:${account.id}`,
        label: `Codex 官方 · ${account.email || account.accountId || account.id}`,
        names:
          account.modelNames ||
          runtimeModels
            .filter((model) =>
              providers.some(
                (provider) =>
                  provider.id === model.providerId && provider.cli === "codex"
              )
            )
            .map((model) => model.name || model.id)
      }))
  ].map(({ value, label, names }) => {
    const children = [
      ...new Set([...names, ...(customModels[value] || [])].filter(Boolean))
    ].map((model) => {
      const data = runtimeModels.find(
        (item) => item.providerId === value && (item.name || item.id) === model
      )
      return {
        value: model,
        label: model,
        ...(chatMenu
          ? {
              tags: [
                ...(value === "local" ? ["本地"] : []),
                ...(data?.catalog?.supportsVision ? ["图片"] : []),
                ...(data?.catalog?.supported_reasoning_levels?.length
                  ? ["推理"]
                  : [])
              ]
            }
          : {})
      }
    })
    if (!children.length)
      children.push({
        value: "",
        label: value === "local" ? "暂无已安装模型" : "暂无配置的模型",
        disabled: true
      })
    return { value, label, children }
  })
}

// 设置页共用共享目录，官方账号只取自己的模型。
export function sharedModelSources(catalog) {
  return assistantModelGroups(catalog)
    .filter((group) => group.value !== "local")
    .map((group) => {
      const models = group.children
        .filter((model) => !model.disabled)
        .map((model) => model.value)
      return {
        id: group.value,
        name: group.label,
        models,
        disabled: !models.length
      }
    })
}

// 按发送时保存的名称显示切换记录，同名模型切换服务商也保留来源。
export function assistantModelSwitch({ from, to }, catalog = {}) {
  const models = [from, to].map(({ model, targetId, providerName }) => {
    if (providerName) return `${providerName} / ${model}`
    if (targetId === "local") return `本地模型 / ${model}`
    const account = catalog.codexAccounts?.find(
      (item) => `account:${item.id}` === targetId
    )
    const source =
      catalog.providers?.find((item) => item.id === targetId)?.name ||
      account?.email ||
      account?.accountId ||
      targetId
    return `${source} / ${model}`
  })
  return `模型已切换 · ${models.join(" → ")}`
}
