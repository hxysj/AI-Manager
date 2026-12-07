import { invoke } from "@tauri-apps/api/core"

export const trafficMonitorApi = {
  // 快照读取失败由流量页面显示，不写入应用诊断日志。
  snapshot: () =>
    invoke("dispatch_api", { channel: "traffic-monitor:snapshot" }),
  installedApps: () =>
    invoke("dispatch_api", { channel: "traffic-monitor:installed-apps" }),
  appIcons: (payload) =>
    invoke("dispatch_api", { channel: "traffic-monitor:app-icons", payload }),
  checkProxy: (payload) =>
    invoke("dispatch_api", { channel: "traffic-monitor:check-proxy", payload }),
  getProfile: () =>
    invoke("dispatch_api", { channel: "traffic-monitor:get-profile" }),
  saveProfile: (payload) =>
    invoke("dispatch_api", {
      channel: "traffic-monitor:save-profile",
      payload
    }),
  previewRule: (payload) =>
    invoke("dispatch_api", { channel: "traffic-monitor:preview-rule", payload })
}
