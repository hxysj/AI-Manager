import { createHash } from "node:crypto"
import { cp, readFile } from "node:fs/promises"
import { direct } from "../extensions/simo/direct-protocol.js"

const manifest = JSON.parse(
  await readFile("extensions/simo/manifest.json", "utf8")
)
const extensionId = createHash("sha256")
  .update(Buffer.from(manifest.key, "base64"))
  .digest("hex")
  .slice(0, 32)
  .replace(/./g, (digit) => "abcdefghijklmnop"[parseInt(digit, 16)])
if (extensionId !== direct.extensionId)
  throw new Error("SIMO 握手来源与扩展 ID 不一致")

const output = "artifacts/simo-direct"
const skill = `${output}/simo-browser-control`
await Promise.all([
  cp("extensions/simo", `${output}/simo`, { recursive: true }),
  cp("src-tauri/resources/simo-browser-control", skill, { recursive: true })
])
console.log(`SIMO: ${output}/simo, ${skill}`)
