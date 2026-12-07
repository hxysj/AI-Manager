import { invoke } from "@tauri-apps/api/core"
import { request } from "../request"

export const trafficMonitorApi = {
  // 快照读取失败由流量页面显示，不写入应用诊断日志。
  snapshot: () =>
    invoke("dispatch_api", { channel: "traffic-monitor:snapshot" }),
  installedApps: () =>
    invoke("dispatch_api", { channel: "traffic-monitor:installed-apps" }),
  appIcons: (payload) =>
    invoke("dispatch_api", { channel: "traffic-monitor:app-icons", payload }),
  checkProxy: (payload) => request("traffic-monitor:check-proxy", payload)
}
