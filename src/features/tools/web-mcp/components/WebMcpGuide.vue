<template>
  <dialog
    ref="guideDialog"
    class="mcp-guide"
    aria-labelledby="web-mcp-guide-title"
    @click.self="guideDialog.close()"
  >
    <div class="mcp-guide-body">
      <header class="mcp-guide-head">
        <h2 id="web-mcp-guide-title" class="mcp-guide-title">
          网页端 MCP 使用手册
        </h2>
        <form class="mcp-guide-actions" method="dialog">
          <button
            class="mcp-guide-close"
            type="submit"
            aria-label="关闭使用手册"
            autofocus
          >
            <X :size="18" aria-hidden="true" />
          </button>
        </form>
      </header>
      <div class="mcp-guide-content">
        <section class="mcp-guide-section">
          <h3 class="mcp-guide-section-title">两端凭据填在哪里</h3>
          <p class="mcp-guide-text">
            ChatGPT 网页端选择 Tunnel ID。Runtime API Key 只填在 AI Manager 的
            ChatGPT 卡片，由本机隧道客户端使用。
          </p>
          <p class="mcp-guide-text">
            Gemini 网页端填写完整 MCP 地址。一次性授权码填在跳转后的 AI Manager
            授权页，之后 Gemini 自动使用 OAuth 访问令牌。
          </p>
        </section>

        <section class="mcp-guide-section">
          <h3 class="mcp-guide-section-title">连接 ChatGPT</h3>
          <ol class="mcp-guide-steps">
            <li class="mcp-guide-step">
              在
              <a
                class="mcp-guide-link"
                href="https://platform.openai.com/settings/organization/tunnels"
                @click.prevent="openLink"
                >OpenAI Platform 的 Tunnels 设置</a
              >
              中创建或复用 Secure MCP Tunnel。 核对关联的 ChatGPT 工作空间，记下
              Tunnel ID。
            </li>
            <li class="mcp-guide-step">
              在
              <a
                class="mcp-guide-link"
                href="https://platform.openai.com/settings/organization/api-keys"
                @click.prevent="openLink"
                >OpenAI Platform 的 API Keys 设置</a
              >
              中创建用于运行隧道的受限密钥，授予 Tunnels 的 Read 和 Use 权限。
              创建或编辑隧道时，管理者需有 Read 和 Manage 权限。
            </li>
            <li class="mcp-guide-step">
              在 ChatGPT 卡片填入 Tunnel ID 和 Runtime API Key
              并「保存」，再打开开关。 Windows 版按需在后台下载并校验 OpenAI
              的隧道运行组件，等待「连接就绪」即可。
            </li>
            <li class="mcp-guide-step">
              打开
              <a
                class="mcp-guide-link"
                href="https://chatgpt.com/plugins"
                @click.prevent="openLink"
                >ChatGPT 插件页</a
              >，切换到已关联的工作空间，添加自定义 MCP 服务。 在 Connection
              中选择 Tunnel，再选择或填入同一个 Tunnel ID。 如果表单要求选择
              Authentication，此连接使用 No Auth。按网页提示创建并连接应用。
              若没有创建入口，检查开发者模式及工作空间权限。
            </li>
          </ol>
          <p class="mcp-guide-text">
            这套配置适用于个人连接。ChatGPT 的项目授权绑定 Tunnel ID，更换 ID
            后需为当前隧道重新保存项目授权。
          </p>
        </section>

        <section class="mcp-guide-section">
          <h3 class="mcp-guide-section-title">连接 Gemini</h3>
          <ol class="mcp-guide-steps">
            <li class="mcp-guide-step">
              默认使用临时的 Quick Tunnel。需要固定域名时，在
              <a
                class="mcp-guide-link"
                href="https://one.dash.cloudflare.com/"
                @click.prevent="openLink"
                >Cloudflare 控制台</a
              >
              创建远程管理的隧道，配置公开主机名并将服务指向
              <code>http://127.0.0.1:8788</code>。在 Gemini
              卡片展开「高级连接设置」， 选择 Named
              Tunnel，保存相同域名、端口和该隧道的 Tunnel Token。
              自定义端口时，在 Cloudflare 中填入相同的端口。
            </li>
            <li class="mcp-guide-step">
              打开 Gemini 卡片的连接开关。Windows 版在需要时会后台下载并校验
              cloudflared。 等到「连接就绪」，点击「复制地址」，保留完整的
              <code>https://…/mcp</code>。
            </li>
            <li class="mcp-guide-step">
              在
              <a
                class="mcp-guide-link"
                href="https://gemini.google.com/apps"
                @click.prevent="openLink"
                >Gemini 的 Connected Apps 设置</a
              >
              中找到 Custom apps，粘贴 MCP 地址并继续。 也可从
              <a
                class="mcp-guide-link"
                href="https://gemini.google.com/devmode"
                @click.prevent="openLink"
                >Gemini 开发者模式</a
              >
              新建自定义应用。 入口可用性以 Google 对账号和地区的要求为准。
            </li>
            <li class="mcp-guide-step">
              启用 DCR 时，支持自动注册的 Gemini 表单可直接继续。
              如果表单要求手工填写 OAuth 客户端，复制 Gemini
              显示的完整回调地址， 到「高级连接设置」签发客户端，把 Client ID 和
              Client Secret 填回 Gemini。
              密钥只在签发或替换时提供，替换会撤销旧客户端的授权。
            </li>
            <li class="mcp-guide-step">
              核对跳转后的授权页域名与卡片上的 MCP 地址域名一致。 回到 AI
              Manager 点击「生成授权码」，在授权页填入并点击「授权」。
              授权码有效期为 5 分钟，只能使用一次。过期后可重新生成。
            </li>
          </ol>
          <p class="mcp-guide-text">
            Quick Tunnel 每次重新建立后都需要重新注册和授权。 Named Tunnel
            在同一 Windows 用户下沿用域名和 Tunnel Token 时，
            重启可恢复有效授权。更换域名或 Tunnel Token 后，需要重新授权 Gemini
            并保存项目授权。
          </p>
        </section>

        <section class="mcp-guide-section">
          <h3 class="mcp-guide-section-title">注册项目并设置目录权限</h3>
          <ol class="mcp-guide-steps">
            <li class="mcp-guide-step">
              在「项目授权」点击「注册目录」，选中本地项目的根目录，再展开列表中的项目。
              注册完成后，还要给需要使用的网页端保存授权。
            </li>
            <li class="mcp-guide-step">
              在对应行填写相对于项目根目录的「授权子目录」，例如
              <code>docs/specs</code>，再点「保存授权」。
              留空并保存会授权整个项目。同一项目可同时授权给 ChatGPT 和
              Gemini，两端的目录范围和写入权限独立设置。
            </li>
            <li class="mcp-guide-step">
              默认只读。需要创建、修改或删除文件时，在对应行勾选「允许创建目录、修改和删除文件」，然后点「保存授权」。
            </li>
            <li class="mcp-guide-step">
              在对应行点「撤销」可收回该端权限。「注销项目」会一并撤销两端授权，本地文件会保留。
            </li>
          </ol>
        </section>

        <section class="mcp-guide-section">
          <h3 class="mcp-guide-section-title">首次调用与活动记录</h3>
          <ol class="mcp-guide-steps">
            <li class="mcp-guide-step">
              在网页端新建对话并选中刚添加的应用，发送「请调用 AI Manager 的
              <code>get_runtime_status</code>
              查看服务状态」。这一步可在授权项目之前完成。
            </li>
            <li class="mcp-guide-step">
              授权后，发送「请用 AI Manager
              列出已授权项目，并读取『项目名』授权目录内的
              <code>guide.md</code>」。把示例替换成实际项目名和文件名。 若已授权
              <code>docs/specs</code>，该目录下的文件直接写
              <code>guide.md</code>。文件须为不超过 64 KiB 的 UTF-8 文本。
            </li>
            <li class="mcp-guide-step">
              开启写入后，可用 <code>create_directory</code> 创建一级目录， 用
              <code>write_project_file</code> 创建 UTF-8 文件。
              修改现有文件前，用 <code>read_files</code> 获取版本，再调用
              <code>apply_project_patch</code> 精确替换，或用
              <code>write_project_file</code> 显式覆盖。<code
                >project_validate</code
              >
              可检查 JSON 和 TOML 语法。
            </li>
            <li class="mcp-guide-step">
              用 <code>delete_project_file</code> 删除单个 UTF-8 文件时，传入
              <code>read_files</code> 返回的最新版本。用
              <code>git_log</code> 查看授权目录的提交摘要，用
              <code>git_diff</code>
              查看指定路径的暂存差异或已跟踪文件的工作区差异。
            </li>
            <li class="mcp-guide-step">
              在 Windows
              桌面端展开项目并点「打开本机终端」，可在项目根目录手动安装 npm
              依赖、启动和停止项目、编译、测试或运行 Git 命令。
            </li>
            <li class="mcp-guide-step">
              在「活动记录」点击「刷新记录」，核对调用来源、工具名、项目、时间和结果。
              以网页端返回的工具结果和对应的成功记录确认调用。
            </li>
          </ol>
        </section>

        <section class="mcp-guide-section">
          <h3 class="mcp-guide-section-title">暂停与排查</h3>
          <p class="mcp-guide-text">
            关闭对应卡片的开关可暂停该端访问。要移除网页端入口，在 ChatGPT 或
            Gemini 的应用管理中断开或移除该应用。
          </p>
          <p class="mcp-guide-text">
            连接失败时，先看卡片报错。下载失败时，确认能访问 GitHub 后重试。
            ChatGPT 检查工作空间、Tunnel ID 和密钥权限。Gemini
            授权失败时，展开「连接诊断」查看最近的公网探测、发现、动态注册、回调响应、
            令牌交换和工具调用。回调响应显示已返回 Google 跳转地址时，
            可结合浏览器页面与令牌交换记录确认流程走到了哪一步。
          </p>
          <p class="mcp-guide-text">
            工具返回无权限时，展开项目检查当前网页端是否已保存授权，并确认文件路径相对于授权目录。
            分享报错时请省略密钥和授权码。
          </p>
        </section>
      </div>
    </div>
  </dialog>
</template>

<script setup>
import { ref } from "vue"
import { X } from "lucide-vue-next"
import { systemApi } from "@/api"
import { createMessage } from "@/utils/message"

const guideDialog = ref(null)

// 使用系统浏览器打开设置页，避免桌面窗口跳出使用手册。
async function openLink(event) {
  const url = event.currentTarget.href
  try {
    await systemApi.openExternal({ url })
  } catch (error) {
    createMessage.error(error.message || String(error))
  }
}

// 浏览器管理模态焦点和 Esc 关闭，关闭后焦点回到手册按钮。
defineExpose({ open: () => guideDialog.value.showModal() })
</script>

<style scoped lang="less">
.mcp-guide {
  width: 660px;
  max-width: calc(100% - 32px);
  max-height: calc(100dvh - 36px);
  padding: 0;
  border: 1px solid var(--color-line);
  border-radius: 12px;
  background: var(--color-panel);
  color: var(--color-text);
  box-shadow: var(--shadow-panel);
  overflow: hidden;

  &[open] {
    display: flex;
  }

  &::backdrop {
    background: rgb(15 23 42 / 28%);
  }

  .mcp-guide-body {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex: 1;
    flex-direction: column;

    .mcp-guide-head {
      display: flex;
      flex: none;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      padding: 10px 20px;
      border-bottom: 1px solid var(--color-line);

      .mcp-guide-title {
        margin: 0;
        font-size: var(--font-size-base);
      }

      .mcp-guide-actions {
        .mcp-guide-close {
          display: flex;
          width: 34px;
          height: 34px;
          align-items: center;
          justify-content: center;
          padding: 0;
          border: 1px solid var(--color-line);
          border-radius: 7px;
          background: var(--color-panel);
          color: var(--color-text-muted);
          cursor: pointer;

          &:hover {
            border-color: var(--color-line-strong);
            background: var(--color-primary-soft);
            color: var(--color-primary);
          }
        }
      }
    }

    .mcp-guide-content {
      display: flex;
      min-height: 0;
      flex-direction: column;
      gap: 16px;
      overflow: auto;
      padding: 14px 20px 20px;

      .mcp-guide-section {
        .mcp-guide-section-title {
          margin: 0 0 6px;
        }

        .mcp-guide-text,
        .mcp-guide-steps {
          margin: 0;
          color: var(--color-text-muted);
          font-size: var(--font-size-sm);
          line-height: 1.65;
        }

        .mcp-guide-steps {
          padding-inline-start: 22px;

          .mcp-guide-step {
            .mcp-guide-link {
              color: var(--color-primary);
              text-decoration: underline;
              text-underline-offset: 3px;
            }

            & + .mcp-guide-step {
              margin-top: 4px;
            }
          }
        }

        .mcp-guide-text + .mcp-guide-text,
        .mcp-guide-steps + .mcp-guide-text {
          margin-top: 4px;
        }
      }
    }
  }
}
</style>
