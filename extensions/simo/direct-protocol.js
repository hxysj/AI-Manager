export const direct = Object.freeze({
  version: 1,
  host: "127.0.0.1",
  port: 38471,
  path: "/simo/v1",
  extensionId: "bdgeggdaaddepidehgjdnpibdlnaghhe",
  heartbeatMs: 15_000,
  leaseMs: 45_000,
  idleMs: 5 * 60_000,
  maxBytes: 256 * 1024
})

export const directAddress = `${direct.host}:${direct.port}`
export const directSubprotocol = `simo.v${direct.version}`
export const uuid =
  /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i
export const object = (value) =>
  value !== null && typeof value === "object" && !Array.isArray(value)

export function fault(code, message) {
  return Object.assign(new Error(message), { code })
}
