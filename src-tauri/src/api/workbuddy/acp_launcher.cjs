'use strict'
// 由 Rust 端写入隔离临时目录并执行。不读取宿主机账号文件，不落盘任何凭据。
// stdin 第一行为私有 bootstrap JSON，其后全部字节保持为原始 ACP JSON-RPC 流。
const fs = require('node:fs')
const path = require('node:path')
const { pathToFileURL } = require('node:url')
const { StringDecoder } = require('node:string_decoder')

function bootstrapLine(stream, limit = 65536) {
  stream.pause()
  return new Promise((resolve, reject) => {
    let pending = Buffer.alloc(0)
    function clean() {
      stream.removeListener('readable', readable)
      stream.removeListener('end', ended)
      stream.removeListener('error', failed)
    }
    function failed() {
      clean()
      reject(new Error('bootstrap unavailable'))
    }
    function ended() {
      failed()
    }
    function readable() {
      let chunk
      while ((chunk = stream.read()) !== null) {
        pending = Buffer.concat([pending, chunk])
        const newline = pending.indexOf(10)
        if (newline < 0) {
          if (pending.length > limit) return failed()
          continue
        }
        if (newline > limit) return failed()
        clean()
        stream.pause()
        const remainder = pending.subarray(newline + 1)
        const line = pending.subarray(0, newline).toString('utf8')
        // 禁止使用 readline，避免预读吞掉第一帧 ACP 消息。
        if (remainder.length) stream.unshift(remainder)
        pending = Buffer.alloc(0)
        try {
          resolve(JSON.parse(line))
        } catch {
          reject(new Error('invalid bootstrap'))
        }
        return
      }
    }
    stream.on('readable', readable)
    stream.once('end', ended)
    stream.once('error', failed)
    readable()
  })
}

function acpOnlyStdout() {
  const write = process.stdout.write.bind(process.stdout)
  const decoder = new StringDecoder('utf8')
  let pending = ''
  process.stdout.write = function (chunk, encoding, callback) {
    const done = typeof encoding === 'function' ? encoding : callback
    pending += typeof chunk === 'string' ? chunk : decoder.write(chunk)
    if (pending.length > 2 * 1024 * 1024) process.exit(75)
    let newline
    while ((newline = pending.indexOf('\n')) >= 0) {
      const line = pending.slice(0, newline)
      pending = pending.slice(newline + 1)
      if (!line.trimStart().startsWith('{')) continue
      try {
        if (JSON.parse(line).jsonrpc === '2.0') write(line + '\n')
      } catch {
        // 丢弃 CLI 诊断输出，防止污染 ACP JSON-RPC 帧。
      }
    }
    if (done) process.nextTick(done)
    return true
  }
  // CLI 日志可能含鉴权诊断信息，静默丢弃不对外暴露。
  process.stderr.write = function (_chunk, encoding, callback) {
    const done = typeof encoding === 'function' ? encoding : callback
    if (done) process.nextTick(done)
    return true
  }
}

async function main() {
  const secret = await bootstrapLine(process.stdin)
  if (
    !secret ||
    typeof secret.accessToken !== 'string' ||
    !secret.accessToken.trim() ||
    typeof secret.cliPath !== 'string' ||
    !path.isAbsolute(secret.cliPath) ||
    !fs.statSync(secret.cliPath).isFile() ||
    typeof secret.model !== 'string' ||
    typeof secret.effort !== 'string'
  ) {
    throw new Error('invalid bootstrap')
  }

  const root = fs.realpathSync(__dirname)
  const home = path.join(root, 'home')
  const profile = path.join(root, 'profile')
  const tmpDir = path.join(root, 'tmp')
  for (const dir of [home, profile, path.join(profile, 'app'), tmpDir]) {
    fs.mkdirSync(dir, { recursive: true, mode: 0o700 })
  }

  // 二次清理进程环境变量，仅保留白名单系统变量与显式代理变量。
  const platform = {}
  for (const key of [
    'PATH', 'SystemRoot', 'SYSTEMROOT', 'WINDIR', 'COMSPEC', 'PATHEXT',
    'HTTP_PROXY', 'HTTPS_PROXY', 'ALL_PROXY', 'NO_PROXY',
    'http_proxy', 'https_proxy', 'all_proxy', 'no_proxy'
  ]) {
    if (process.env[key]) platform[key] = process.env[key]
  }
  for (const key of Object.keys(process.env)) delete process.env[key]

  const isDomestic = secret.domestic === true
  const dataFolder = isDomestic ? '.workbuddy' : '.workbuddy-ai'

  Object.assign(process.env, platform, {
    HOME: home,
    USERPROFILE: home,
    APPDATA: path.join(home, 'AppData', 'Roaming'),
    LOCALAPPDATA: path.join(home, 'AppData', 'Local'),
    TMPDIR: tmpDir,
    TMP: tmpDir,
    TEMP: tmpDir,
    CODEBUDDY_CONFIG_DIR: profile,
    WORKBUDDY_CONFIG_DIR: profile,
    WORKBUDDY_USER_DATA_DIR: path.join(profile, 'app'),
    CODEBUDDY_PROJECT_CONFIG_DIR: dataFolder,
    WORKBUDDY_DATA_FOLDER_NAME: dataFolder,
    CODEBUDDY_HOST: 'workbuddy-desktop',
    CODEBUDDY_FORCE_LITE_WB_BUNDLE: '1',
    CODEBUDDY_AUTH_TOKEN: secret.accessToken,
    SERVER__HOST: '127.0.0.1',
    CODEBUDDY_DISABLE_PRODUCT_CACHE: '1',
    CODEBUDDY_DISABLE_SESSION_HISTORY_CLEANUP: '1',
    CODEBUDDY_PLUGIN_BACKGROUND_MANAGEMENT: '0',
    CODEBUDDY_DISABLE_PLUGIN_INSTALLS: '1',
    CODEBUDDY_DISABLE_EXTENDED_PLUGIN_HOOKS: '1',
    CODEBUDDY_CODE_DISABLE_BACKGROUND_TASKS: '1',
    CODEBUDDY_DISABLE_BUILTIN_SUBAGENTS: '1',
    CODEBUDDY_DISABLE_AUTO_MEMORY: '1',
    CODEBUDDY_DISABLE_PARENT_MEMORY: '1',
    CODEBUDDY_DISABLE_CRON: '1',
    CODEBUDDY_DISABLE_WORKFLOWS: '1',
    CODEBUDDY_DISABLE_FILE_LOGS: '1',
    CODEBUDDY_DISABLE_TRACE_COLLECTOR: '1',
    CODEBUDDY_CODE_DISABLE_FILE_CHECKPOINTING: '1',
    CODEBUDDY_CODE_DISABLE_TERMINAL_TITLE: '1',
    CODEBUDDY_BASH_AUTO_BACKGROUND_DISABLED: '1',
    CODEBUDDY_MAX_RETRIES: '0',
    CODEBUDDY_MODEL_401_MAX_RETRIES: '0',
    CODEBUDDY_RETRY_WATCHDOG: '0',
    DISABLE_AUTOUPDATER: '1',
    DISABLE_TELEMETRY: '1',
    DISABLE_GALILEO: '1',
    DO_NOT_TRACK: '1',
    OTEL_SDK_DISABLED: 'true',
    LANG: 'en_US.UTF-8'
  })

  if (isDomestic) {
    process.env.CODEBUDDY_INTERNET_ENVIRONMENT = 'internal'
    process.env.CODEBUDDY_COPILOT_INTERNET_ENVIRONMENT = 'internal'
  } else {
    delete process.env.CODEBUDDY_INTERNET_ENVIRONMENT
    delete process.env.CODEBUDDY_COPILOT_INTERNET_ENVIRONMENT
  }

  // 仅启用客户端声明且当前 CLI 构建支持 ACP 拦截回调的内置工具，避免绕过网关直接操作宿主机。
  const tools =
    secret.webSearch === true ? ['DelegateTool', 'WebSearch'] : ['DelegateTool']
  const capabilities = secret.clientCapabilities
  const mode = secret.fullAccess === true ? 'bypassPermissions' : 'dontAsk'
  const cliPath = fs.realpathSync(secret.cliPath)
  const cliSource = capabilities ? fs.readFileSync(cliPath) : null
  const supportsIntercept = name =>
    cliSource?.includes('tryAcpIntercept(') &&
    cliSource.includes(`.isSupport${name}()`) &&
    cliSource.includes(`.call${name}(`)

  if (capabilities?.fs?.readTextFile && supportsIntercept('Read')) {
    tools.push('Read')
  }
  if (capabilities?.fs?.writeTextFile && supportsIntercept('Write')) {
    tools.push('Write')
    if (tools.includes('Read')) {
      for (const name of ['Edit', 'MultiEdit']) {
        if (supportsIntercept(name)) tools.push(name)
      }
    }
  }
  if (capabilities?.terminal && supportsIntercept('Bash')) {
    tools.push('Bash')
  }

  const settingsPath = path.join(profile, 'settings.json')
  fs.writeFileSync(
    settingsPath,
    JSON.stringify({
      autoUpdates: false,
      daemon: { preventSleep: false },
      autoCompactEnabled: false,
      promptSuggestionEnabled: false,
      fileCheckpointingEnabled: false,
      enabledPlugins: {},
      extraKnownMarketplaces: {},
      hooks: {},
      enableAllProjectMcpServers: false,
      enabledMcpjsonServers: [],
      disableWorkflows: true,
      memory: { enabled: false, autoMemoryEnabled: false, parentDiscovery: false },
      subagents: {},
      permissions: { defaultMode: mode, allow: tools }
    }),
    { mode: 0o600 }
  )

  const model = secret.model
  const effort = secret.effort
  secret.accessToken = ''
  acpOnlyStdout()

  process.argv = [
    process.execPath,
    cliPath,
    '--serve',
    '--host',
    '127.0.0.1',
    '--port',
    '0',
    '--auth',
    'password',
    '--acp',
    '--acp-transport',
    'stdio',
    '--tools',
    tools.join(','),
    '--allowedTools',
    tools.join(','),
    '--permission-mode',
    mode,
    '--strict-mcp-config',
    '--setting-sources',
    '',
    '--settings',
    settingsPath,
    '--system-prompt',
    'Use the available built-in tools and registered DelegateTool operations. ' +
      'File and terminal operations run through the client. Use DelegateTool for patches, ' +
      'long-running commands, background work and any operations without a native interface. ' +
      'Respect denied requests. Report tool results accurately and complete the response.'
  ]
  if (secret.persistSession !== true) {
    process.argv.push('--no-session-persistence')
  }
  if (model) process.argv.push('--model', model)
  if (effort) process.argv.push('--effort', effort)

  if (cliPath.endsWith('.mjs')) {
    await import(pathToFileURL(cliPath).href)
  } else {
    require(cliPath)
  }
}

main().catch(() => {
  process.exitCode = 70
})
