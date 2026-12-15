const status = document.querySelector("#status")
async function refresh() {
  const state = await chrome.runtime
    .sendMessage({ type: "simo-direct-status" })
    .catch(() => null)
  status.textContent = !state
    ? "暂时无法读取连接状态"
    : !state.supported
      ? "外部接管需要 Chrome 141 或以上版本"
      : !state.connected
        ? "等待本机 Agent"
        : state.state === "standby"
          ? "本机 Agent 已连接，等待接管"
          : "外部 Agent 已接管或正在交接"
}
await refresh()
setInterval(refresh, 3000)
