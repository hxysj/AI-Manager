<template>
  <section class="vault-root">
    <p v-if="notice" class="vault-notice" role="status">{{ notice }}</p>
    <p v-if="error" class="vault-error" role="alert">
      <span>{{ error }}</span>
      <button class="vault-link" type="button" @click="error = ''">收起</button>
    </p>

    <div v-if="loading && !ready" class="vault-center-card">
      <Lock :size="28" />
      <p class="vault-muted">正在检查加密便签状态…</p>
    </div>

    <div v-else-if="!status.enabled" class="vault-center-card">
      <div class="vault-hero-badge"><ShieldCheck :size="28" /></div>
      <h3 class="vault-card-title">
        {{ status.configured ? "重新开启加密便签" : "开启加密便签" }}
      </h3>
      <p class="vault-card-desc">
        <template v-if="status.configured">
          加密便签当前已关闭，原有
          {{
            status.itemCount
          }}
          条加密记录仍以密文保留在本地数据库中。输入原密码即可重新开启。
        </template>
        <template v-else>
          像备忘录一样记录日常私密内容、随手想法或账号密码。所有内容使用本地
          AES-256-GCM 独立加密，随主库备份，不参与普通搜索与 AI 读取。
        </template>
      </p>

      <form class="vault-form" @submit.prevent="handleEnable">
        <label class="vault-field">
          <span>{{ status.configured ? "输入原密码" : "设置访问密码" }}</span>
          <div class="vault-input-wrap">
            <input
              v-model="enableForm.password"
              :type="showEnablePwd ? 'text' : 'password'"
              autocomplete="new-password"
              :placeholder="
                status.configured ? '请输入之前设置的密码' : '至少 4 位字符'
              "
              required
            />
            <button
              type="button"
              class="vault-icon-btn"
              @click="showEnablePwd = !showEnablePwd"
            >
              <EyeOff v-if="showEnablePwd" :size="15" />
              <Eye v-else :size="15" />
            </button>
          </div>
        </label>

        <label v-if="!status.configured" class="vault-field">
          <span>确认访问密码</span>
          <input
            v-model="enableForm.confirmPassword"
            :type="showEnablePwd ? 'text' : 'password'"
            autocomplete="new-password"
            placeholder="再次输入密码"
            required
          />
        </label>

        <label v-if="!status.configured" class="vault-field">
          <span>密码提示（可选）</span>
          <input
            v-model="enableForm.hint"
            type="text"
            maxlength="80"
            placeholder="仅用于提醒自己，请勿填写密码本身"
          />
        </label>

        <button
          class="vault-btn vault-btn-primary vault-btn-block"
          type="submit"
          :disabled="submitting"
        >
          <LockOpen :size="15" />
          <span>{{
            submitting
              ? "处理中…"
              : status.configured
                ? "验证密码并重新开启"
                : "开启加密便签"
          }}</span>
        </button>
      </form>
      <p class="vault-footnote">
        密码仅在本地派生密钥，忘记密码将无法解密已有记录。
      </p>
    </div>

    <div v-else-if="!status.unlocked" class="vault-center-card">
      <div class="vault-hero-badge"><Lock :size="28" /></div>
      <h3 class="vault-card-title">加密便签已锁定</h3>
      <p class="vault-card-desc">
        请输入访问密码以解锁查看与编辑（当前共
        {{ status.itemCount }} 条加密记录）。
      </p>
      <p v-if="status.hint" class="vault-hint-pill">
        密码提示：{{ status.hint }}
      </p>

      <form class="vault-form" @submit.prevent="handleUnlock">
        <label class="vault-field">
          <span>访问密码</span>
          <div class="vault-input-wrap">
            <input
              ref="unlockInput"
              v-model="unlockPassword"
              :type="showUnlockPwd ? 'text' : 'password'"
              autocomplete="current-password"
              placeholder="输入加密便签密码"
              required
            />
            <button
              type="button"
              class="vault-icon-btn"
              @click="showUnlockPwd = !showUnlockPwd"
            >
              <EyeOff v-if="showUnlockPwd" :size="15" />
              <Eye v-else :size="15" />
            </button>
          </div>
        </label>
        <button
          class="vault-btn vault-btn-primary vault-btn-block"
          type="submit"
          :disabled="submitting"
        >
          <LockOpen :size="15" />
          <span>{{ submitting ? "解锁中…" : "解锁进入" }}</span>
        </button>
      </form>
    </div>

    <div v-else class="vault-workspace">
      <div class="vault-topbar">
        <div class="vault-topbar-info">
          <ShieldCheck :size="16" class="vault-status-ok" />
          <span>已解锁 · 共 {{ items.length }} 条加密记录</span>
          <span class="vault-muted">（15 分钟无操作自动锁定）</span>
        </div>
        <div class="vault-topbar-actions">
          <button class="vault-btn" type="button" @click="openPasswordModal">
            <KeyRound :size="14" /><span>修改密码</span>
          </button>
          <button class="vault-btn" type="button" @click="handleLock">
            <Lock :size="14" /><span>立即锁定</span>
          </button>
          <button
            class="vault-btn vault-btn-danger-ghost"
            type="button"
            @click="openDisableModal"
          >
            <ShieldOff :size="14" /><span>关闭功能</span>
          </button>
        </div>
      </div>

      <div class="vault-split">
        <aside class="vault-list-pane">
          <div class="vault-list-toolbar">
            <label class="vault-search">
              <Search :size="14" />
              <input
                v-model="keyword"
                type="text"
                placeholder="搜索标题、正文、标签或账号…"
              />
            </label>
            <button
              class="vault-btn vault-btn-primary"
              type="button"
              @click="createNewDraft"
            >
              <Plus :size="15" /><span>新建</span>
            </button>
          </div>

          <div v-if="!filteredItems.length" class="vault-list-empty">
            <StickyNote :size="24" />
            <span>{{
              items.length ? "没有匹配的加密记录" : "还没有加密便签"
            }}</span>
            <span class="vault-muted"
              >点击“新建”开始记录日常备忘或账号密码</span
            >
          </div>

          <ul v-else class="vault-list">
            <li
              v-for="item in filteredItems"
              :key="item.id"
              class="vault-list-item"
              :class="{ 'is-active': activeId === item.id }"
              @click="selectItem(item)"
            >
              <div class="vault-list-item-head">
                <span class="vault-list-item-title">
                  <Pin v-if="item.pinned" :size="12" class="vault-pin-icon" />
                  {{ item.title || "未命名加密便签" }}
                </span>
                <span class="vault-list-item-time">{{
                  formatTime(item.updatedAt)
                }}</span>
              </div>
              <p class="vault-list-item-snippet">{{ snippetOf(item) }}</p>
              <div class="vault-list-item-meta">
                <span
                  v-if="item.username || item.password || item.site"
                  class="vault-badge-cred"
                >
                  <KeyRound :size="11" /><span>{{
                    item.site || "账号密码"
                  }}</span>
                </span>
                <span
                  v-for="tag in (item.tags || []).slice(0, 3)"
                  :key="tag"
                  class="vault-tag"
                  >#{{ tag }}</span
                >
              </div>
            </li>
          </ul>
        </aside>

        <section class="vault-editor-pane">
          <div v-if="!draft" class="vault-editor-empty">
            <LockOpen :size="30" />
            <p>选择左侧一条加密便签，或新建一条记录</p>
            <button
              class="vault-btn vault-btn-primary"
              type="button"
              @click="createNewDraft"
            >
              <Plus :size="15" /><span>新建加密便签</span>
            </button>
          </div>

          <div
            v-else
            class="vault-editor"
            @keydown.meta.s.prevent="saveDraft"
            @keydown.ctrl.s.prevent="saveDraft"
          >
            <div class="vault-editor-header">
              <input
                v-model="draft.title"
                class="vault-title-input"
                type="text"
                placeholder="输入便签标题…"
              />
              <div class="vault-editor-actions">
                <button
                  class="vault-btn"
                  :class="{ 'is-pinned': draft.pinned }"
                  type="button"
                  @click="draft.pinned = !draft.pinned"
                >
                  <Pin :size="14" /><span>{{
                    draft.pinned ? "已置顶" : "置顶"
                  }}</span>
                </button>
                <button
                  v-if="draft.id"
                  class="vault-btn vault-btn-danger-ghost"
                  type="button"
                  @click="deleteCurrent"
                >
                  <Trash2 :size="14" /><span>删除</span>
                </button>
                <button
                  class="vault-btn vault-btn-primary"
                  type="button"
                  :disabled="saving"
                  @click="saveDraft"
                >
                  <Save :size="14" /><span>{{
                    saving ? "保存中…" : "保存"
                  }}</span>
                </button>
              </div>
            </div>

            <div class="vault-meta-row">
              <input
                v-model="draft.tagsText"
                class="vault-tags-input"
                type="text"
                placeholder="标签（逗号分隔，如：日常, 账号, 银行）"
              />
              <button
                class="vault-link"
                type="button"
                @click="showCredPanel = !showCredPanel"
              >
                <KeyRound :size="13" /><span>{{
                  showCredPanel ? "收起账号密码栏" : "添加/查看账号密码"
                }}</span>
              </button>
            </div>

            <div v-if="showCredPanel" class="vault-cred-box">
              <div class="vault-cred-grid">
                <label class="vault-field">
                  <span>站点 / 应用名称</span>
                  <input
                    v-model="draft.site"
                    type="text"
                    placeholder="例如：GitHub / 招商银行"
                  />
                </label>
                <label class="vault-field">
                  <span>账号 / 用户名</span>
                  <div class="vault-input-wrap">
                    <input
                      v-model="draft.username"
                      type="text"
                      placeholder="邮箱、手机号或用户名"
                    />
                    <button
                      v-if="draft.username"
                      type="button"
                      class="vault-icon-btn"
                      title="复制账号"
                      @click="copyText(draft.username, '账号')"
                    >
                      <Copy :size="14" />
                    </button>
                  </div>
                </label>
                <label class="vault-field vault-cred-full">
                  <span>密码</span>
                  <div class="vault-input-wrap">
                    <input
                      v-model="draft.password"
                      :type="showItemPwd ? 'text' : 'password'"
                      autocomplete="off"
                      placeholder="输入或生成强密码"
                    />
                    <button
                      type="button"
                      class="vault-icon-btn"
                      @click="showItemPwd = !showItemPwd"
                    >
                      <EyeOff v-if="showItemPwd" :size="14" />
                      <Eye v-else :size="14" />
                    </button>
                    <button
                      type="button"
                      class="vault-icon-btn"
                      title="生成随机强密码"
                      @click="generatePassword"
                    >
                      <RefreshCw :size="14" />
                    </button>
                    <button
                      v-if="draft.password"
                      type="button"
                      class="vault-icon-btn"
                      title="复制密码"
                      @click="copyText(draft.password, '密码')"
                    >
                      <Copy :size="14" />
                    </button>
                  </div>
                </label>
              </div>
            </div>

            <textarea
              v-model="draft.content"
              class="vault-body-textarea"
              placeholder="在这里自由记录日常备忘、私密想法、重要凭证备注或恢复码…（支持 Ctrl/Cmd + S 快速保存）"
            />
          </div>
        </section>
      </div>
    </div>

    <BaseModal
      v-if="passwordModalOpen"
      title="修改加密便签密码"
      @close="passwordModalOpen = false"
    >
      <form class="vault-form" @submit.prevent="handleChangePassword">
        <label class="vault-field">
          <span>当前密码</span>
          <input
            v-model="pwdForm.currentPassword"
            type="password"
            autocomplete="current-password"
            required
          />
        </label>
        <label class="vault-field">
          <span>新密码</span>
          <input
            v-model="pwdForm.newPassword"
            type="password"
            autocomplete="new-password"
            placeholder="至少 4 位字符"
            required
          />
        </label>
        <label class="vault-field">
          <span>确认新密码</span>
          <input
            v-model="pwdForm.confirmPassword"
            type="password"
            autocomplete="new-password"
            required
          />
        </label>
        <label class="vault-field">
          <span>密码提示（可选）</span>
          <input v-model="pwdForm.hint" type="text" maxlength="80" />
        </label>
        <div class="vault-modal-actions">
          <button
            class="vault-btn"
            type="button"
            @click="passwordModalOpen = false"
          >
            取消
          </button>
          <button
            class="vault-btn vault-btn-primary"
            type="submit"
            :disabled="submitting"
          >
            {{ submitting ? "重新加密中…" : "确认修改" }}
          </button>
        </div>
      </form>
    </BaseModal>

    <BaseModal
      v-if="disableModalOpen"
      title="关闭加密便签"
      @close="disableModalOpen = false"
    >
      <form class="vault-form" @submit.prevent="handleDisable">
        <p class="vault-muted">
          关闭后将隐藏加密内容，下次使用需重新验证密码开启。
        </p>
        <label class="vault-field">
          <span>验证当前密码</span>
          <input
            v-model="disableForm.password"
            type="password"
            autocomplete="current-password"
            required
          />
        </label>
        <label class="vault-checkbox">
          <input v-model="disableForm.clearData" type="checkbox" />
          <span>同时彻底清空所有加密便签数据（不可恢复）</span>
        </label>
        <div class="vault-modal-actions">
          <button
            class="vault-btn"
            type="button"
            @click="disableModalOpen = false"
          >
            取消
          </button>
          <button
            class="vault-btn vault-btn-danger"
            type="submit"
            :disabled="submitting"
          >
            {{ submitting ? "处理中…" : "确认关闭" }}
          </button>
        </div>
      </form>
    </BaseModal>
  </section>
</template>

<script setup>
import { computed, nextTick, onMounted, ref } from "vue"
import {
  Copy,
  Eye,
  EyeOff,
  KeyRound,
  Lock,
  LockOpen,
  Pin,
  Plus,
  RefreshCw,
  Save,
  Search,
  ShieldCheck,
  ShieldOff,
  StickyNote,
  Trash2
} from "lucide-vue-next"
import BaseModal from "@/components/BaseModal.vue"
import { quickNotesApi } from "@/api/modules/quick-notes"
import { formatDateTime } from "@/utils/formatters"

const ready = ref(false)
const loading = ref(false)
const submitting = ref(false)
const saving = ref(false)
const error = ref("")
const notice = ref("")
let noticeTimer = null

const status = ref({
  configured: false,
  enabled: false,
  unlocked: false,
  hint: "",
  itemCount: 0
})
const items = ref([])
const keyword = ref("")
const activeId = ref("")
const draft = ref(null)
const showCredPanel = ref(false)
const showItemPwd = ref(false)
const showEnablePwd = ref(false)
const enableForm = ref({ password: "", confirmPassword: "", hint: "" })
const unlockPassword = ref("")
const showUnlockPwd = ref(false)
const unlockInput = ref(null)
const passwordModalOpen = ref(false)
const pwdForm = ref({
  currentPassword: "",
  newPassword: "",
  confirmPassword: "",
  hint: ""
})
const disableModalOpen = ref(false)
const disableForm = ref({ password: "", clearData: false })

const filteredItems = computed(() => {
  const q = keyword.value.trim().toLowerCase()
  if (!q) return items.value
  return items.value.filter((item) =>
    [item.title, item.content, item.site, item.username, ...(item.tags || [])]
      .filter(Boolean)
      .join(" ")
      .toLowerCase()
      .includes(q)
  )
})

function showNotice(text) {
  notice.value = text
  clearTimeout(noticeTimer)
  noticeTimer = setTimeout(() => {
    notice.value = ""
  }, 2600)
}

function formatTime(ts) {
  if (!ts) return ""
  try {
    return formatDateTime(ts)
  } catch {
    return new Date(ts).toLocaleString()
  }
}

function snippetOf(item) {
  const body = (item.content || "").trim()
  if (body) return body.slice(0, 72)
  if (item.username) return `账号：${item.username}`
  return "暂无正文内容"
}

function clearPlaintextState() {
  items.value = []
  activeId.value = ""
  draft.value = null
  showItemPwd.value = false
  showCredPanel.value = false
}

async function refreshStatus() {
  loading.value = true
  error.value = ""
  try {
    const res = await quickNotesApi.invoke("vault-status", {})
    status.value = {
      configured: Boolean(res?.configured),
      enabled: Boolean(res?.enabled),
      unlocked: Boolean(res?.unlocked),
      hint: res?.hint || "",
      itemCount: Number(res?.itemCount || 0)
    }
    if (status.value.enabled && status.value.unlocked) {
      await loadItems()
    } else {
      clearPlaintextState()
      if (status.value.enabled && !status.value.unlocked) {
        await nextTick()
        unlockInput.value?.focus()
      }
    }
  } catch (err) {
    error.value = err?.message || String(err)
  } finally {
    loading.value = false
    ready.value = true
  }
}

async function loadItems() {
  const res = await quickNotesApi.invoke("vault-list", {})
  items.value = Array.isArray(res?.items) ? res.items : []
  status.value.itemCount = items.value.length
  if (activeId.value) {
    const found = items.value.find((it) => it.id === activeId.value)
    if (found) {
      selectItem(found)
      return
    }
  }
  if (items.value.length && !draft.value) selectItem(items.value[0])
}

function selectItem(item) {
  activeId.value = item.id
  showItemPwd.value = false
  draft.value = {
    id: item.id,
    title: item.title || "",
    content: item.content || "",
    tagsText: (item.tags || []).join(", "),
    site: item.site || "",
    username: item.username || "",
    password: item.password || "",
    pinned: Boolean(item.pinned)
  }
  showCredPanel.value = Boolean(item.site || item.username || item.password)
}

function createNewDraft() {
  activeId.value = ""
  showItemPwd.value = false
  showCredPanel.value = false
  draft.value = {
    id: "",
    title: "",
    content: "",
    tagsText: "",
    site: "",
    username: "",
    password: "",
    pinned: false
  }
}

async function handleEnable() {
  error.value = ""
  if (
    !status.value.configured &&
    enableForm.value.password !== enableForm.value.confirmPassword
  ) {
    error.value = "两次输入的密码不一致"
    return
  }
  submitting.value = true
  try {
    const res = await quickNotesApi.invoke("vault-enable", {
      password: enableForm.value.password,
      confirmPassword: enableForm.value.confirmPassword,
      hint: enableForm.value.hint
    })
    enableForm.value = { password: "", confirmPassword: "", hint: "" }
    status.value = {
      configured: Boolean(res?.configured),
      enabled: Boolean(res?.enabled),
      unlocked: Boolean(res?.unlocked),
      hint: res?.hint || "",
      itemCount: Number(res?.itemCount || 0)
    }
    await loadItems()
    showNotice("加密便签已开启")
  } catch (err) {
    error.value = err?.message || String(err)
  } finally {
    submitting.value = false
  }
}

async function handleUnlock() {
  error.value = ""
  submitting.value = true
  try {
    const res = await quickNotesApi.invoke("vault-unlock", {
      password: unlockPassword.value
    })
    unlockPassword.value = ""
    status.value = {
      configured: Boolean(res?.configured),
      enabled: Boolean(res?.enabled),
      unlocked: Boolean(res?.unlocked),
      hint: res?.hint || "",
      itemCount: Number(res?.itemCount || 0)
    }
    items.value = Array.isArray(res?.items) ? res.items : []
    if (items.value.length) selectItem(items.value[0])
    else draft.value = null
  } catch (err) {
    error.value = err?.message || String(err)
  } finally {
    submitting.value = false
  }
}

async function handleLock() {
  error.value = ""
  try {
    await quickNotesApi.invoke("vault-lock", {})
    status.value.unlocked = false
    clearPlaintextState()
    showNotice("加密便签已锁定")
    await nextTick()
    unlockInput.value?.focus()
  } catch (err) {
    error.value = err?.message || String(err)
  }
}

async function saveDraft() {
  if (!draft.value) return
  error.value = ""
  saving.value = true
  try {
    const tags = draft.value.tagsText
      .split(/[,，]/)
      .map((s) => s.trim())
      .filter(Boolean)
    const saved = await quickNotesApi.invoke("vault-save", {
      id: draft.value.id || undefined,
      title: draft.value.title,
      content: draft.value.content,
      tags,
      site: draft.value.site,
      username: draft.value.username,
      password: draft.value.password,
      pinned: draft.value.pinned
    })
    activeId.value = saved.id
    await loadItems()
    showNotice("已加密保存")
  } catch (err) {
    const msg = err?.message || String(err)
    error.value = msg
    if (msg.includes("已锁定")) {
      status.value.unlocked = false
      clearPlaintextState()
    }
  } finally {
    saving.value = false
  }
}

async function deleteCurrent() {
  if (!draft.value?.id) return
  if (!window.confirm("确定要永久删除这条加密便签吗？删除后无法恢复。")) return
  error.value = ""
  try {
    await quickNotesApi.invoke("vault-delete", { id: draft.value.id })
    activeId.value = ""
    draft.value = null
    await loadItems()
    showNotice("已删除加密便签")
  } catch (err) {
    error.value = err?.message || String(err)
  }
}

function generatePassword() {
  if (!draft.value) return
  const charset =
    "ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789!@#$%^&*-_"
  const buf = new Uint32Array(18)
  window.crypto.getRandomValues(buf)
  let out = ""
  for (let i = 0; i < buf.length; i += 1)
    out += charset[buf[i] % charset.length]
  draft.value.password = out
  showItemPwd.value = true
  showNotice("已生成 18 位强密码")
}

async function copyText(text, label) {
  try {
    await navigator.clipboard.writeText(text)
    showNotice(`已复制${label}`)
  } catch {
    error.value = `复制${label}失败，请手动复制`
  }
}

function openPasswordModal() {
  pwdForm.value = {
    currentPassword: "",
    newPassword: "",
    confirmPassword: "",
    hint: status.value.hint || ""
  }
  passwordModalOpen.value = true
}

async function handleChangePassword() {
  error.value = ""
  if (pwdForm.value.newPassword !== pwdForm.value.confirmPassword) {
    error.value = "两次输入的新密码不一致"
    return
  }
  submitting.value = true
  try {
    const res = await quickNotesApi.invoke("vault-change-password", {
      currentPassword: pwdForm.value.currentPassword,
      newPassword: pwdForm.value.newPassword,
      confirmPassword: pwdForm.value.confirmPassword,
      hint: pwdForm.value.hint
    })
    status.value.hint = res?.hint ?? pwdForm.value.hint
    passwordModalOpen.value = false
    showNotice(`密码已更新，并重新加密了 ${res?.reencryptedCount ?? 0} 条记录`)
  } catch (err) {
    error.value = err?.message || String(err)
  } finally {
    submitting.value = false
  }
}

function openDisableModal() {
  disableForm.value = { password: "", clearData: false }
  disableModalOpen.value = true
}

async function handleDisable() {
  error.value = ""
  submitting.value = true
  try {
    const res = await quickNotesApi.invoke("vault-disable", {
      password: disableForm.value.password,
      clearData: disableForm.value.clearData
    })
    disableModalOpen.value = false
    status.value = {
      configured: Boolean(res?.configured),
      enabled: Boolean(res?.enabled),
      unlocked: false,
      hint: res?.hint || "",
      itemCount: Number(res?.itemCount || 0)
    }
    clearPlaintextState()
    showNotice(
      disableForm.value.clearData
        ? "已关闭加密便签并清空数据"
        : "已关闭加密便签"
    )
  } catch (err) {
    error.value = err?.message || String(err)
  } finally {
    submitting.value = false
  }
}

onMounted(refreshStatus)
</script>

<style scoped lang="less">
.vault-root {
  display: flex;
  flex-direction: column;
  gap: 12px;
  flex: 1;
  min-height: 0;
}
.vault-notice {
  margin: 0;
  padding: 8px 12px;
  border-radius: 8px;
  font-size: 13px;
  background: rgba(16, 185, 129, 0.12);
  color: #10b981;
}
.vault-error {
  margin: 0;
  padding: 8px 12px;
  border-radius: 8px;
  font-size: 13px;
  background: rgba(239, 68, 68, 0.12);
  color: #ef4444;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}
.vault-center-card {
  margin: 32px auto;
  width: 100%;
  max-width: 440px;
  padding: 28px 24px;
  border-radius: 14px;
  border: 1px solid var(--border-subtle, rgba(128, 128, 128, 0.2));
  background: var(--bg-surface, rgba(255, 255, 255, 0.04));
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
  gap: 12px;
}
.vault-hero-badge {
  width: 52px;
  height: 52px;
  border-radius: 14px;
  display: grid;
  place-items: center;
  background: rgba(99, 102, 241, 0.14);
  color: var(--accent-primary, #6366f1);
}
.vault-card-title {
  margin: 0;
  font-size: 18px;
  font-weight: 600;
}
.vault-card-desc {
  margin: 0;
  font-size: 13px;
  line-height: 1.6;
  color: var(--text-secondary, #8c8c8c);
}
.vault-hint-pill {
  margin: 0;
  padding: 4px 10px;
  border-radius: 999px;
  font-size: 12px;
  background: rgba(99, 102, 241, 0.1);
  color: var(--text-secondary, #8c8c8c);
}
.vault-form {
  width: 100%;
  display: flex;
  flex-direction: column;
  gap: 12px;
  text-align: left;
  margin-top: 6px;
}
.vault-field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12px;
  color: var(--text-secondary, #8c8c8c);
}
.vault-field input {
  width: 100%;
  box-sizing: border-box;
  padding: 8px 10px;
  border-radius: 8px;
  border: 1px solid var(--border-subtle, rgba(128, 128, 128, 0.25));
  background: var(--bg-elevated, transparent);
  color: inherit;
  font-size: 13px;
}
.vault-input-wrap {
  display: flex;
  align-items: center;
  gap: 6px;
}
.vault-input-wrap input {
  flex: 1;
  min-width: 0;
}
.vault-icon-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 30px;
  height: 30px;
  border-radius: 7px;
  border: 1px solid var(--border-subtle, rgba(128, 128, 128, 0.25));
  background: transparent;
  color: inherit;
  cursor: pointer;
}
.vault-icon-btn:hover {
  background: rgba(128, 128, 128, 0.12);
}
.vault-footnote {
  margin: 4px 0 0;
  font-size: 12px;
  color: var(--text-secondary, #8c8c8c);
}
.vault-workspace {
  display: flex;
  flex-direction: column;
  gap: 12px;
  flex: 1;
  min-height: 0;
}
.vault-topbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 8px;
  padding: 10px 14px;
  border-radius: 10px;
  border: 1px solid var(--border-subtle, rgba(128, 128, 128, 0.2));
  background: var(--bg-surface, rgba(255, 255, 255, 0.03));
}
.vault-topbar-info {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
}
.vault-status-ok {
  color: #10b981;
}
.vault-topbar-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}
.vault-split {
  display: grid;
  grid-template-columns: 290px minmax(0, 1fr);
  gap: 12px;
  flex: 1;
  min-height: 480px;
}
.vault-list-pane,
.vault-editor-pane {
  border-radius: 12px;
  border: 1px solid var(--border-subtle, rgba(128, 128, 128, 0.2));
  background: var(--bg-surface, rgba(255, 255, 255, 0.03));
  display: flex;
  flex-direction: column;
  min-height: 0;
  overflow: hidden;
}
.vault-list-toolbar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px;
  border-bottom: 1px solid var(--border-subtle, rgba(128, 128, 128, 0.16));
}
.vault-search {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 6px 9px;
  border-radius: 8px;
  border: 1px solid var(--border-subtle, rgba(128, 128, 128, 0.22));
}
.vault-search input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  color: inherit;
  font-size: 13px;
}
.vault-list {
  list-style: none;
  margin: 0;
  padding: 8px;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.vault-list-item {
  padding: 10px 11px;
  border-radius: 9px;
  border: 1px solid transparent;
  cursor: pointer;
  display: flex;
  flex-direction: column;
  gap: 5px;
}
.vault-list-item:hover {
  background: rgba(128, 128, 128, 0.08);
}
.vault-list-item.is-active {
  border-color: var(--accent-primary, #6366f1);
  background: rgba(99, 102, 241, 0.1);
}
.vault-list-item-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}
.vault-list-item-title {
  font-size: 13px;
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.vault-pin-icon {
  color: var(--accent-primary, #6366f1);
  flex-shrink: 0;
}
.vault-list-item-time {
  font-size: 11px;
  color: var(--text-secondary, #8c8c8c);
  flex-shrink: 0;
}
.vault-list-item-snippet {
  margin: 0;
  font-size: 12px;
  color: var(--text-secondary, #8c8c8c);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.vault-list-item-meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 5px;
}
.vault-badge-cred {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 1px 6px;
  border-radius: 999px;
  font-size: 11px;
  background: rgba(99, 102, 241, 0.14);
  color: var(--accent-primary, #6366f1);
}
.vault-tag {
  font-size: 11px;
  color: var(--text-secondary, #8c8c8c);
}
.vault-list-empty,
.vault-editor-empty {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 24px;
  text-align: center;
  color: var(--text-secondary, #8c8c8c);
}
.vault-editor {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  padding: 14px 16px;
  gap: 10px;
}
.vault-editor-header {
  display: flex;
  align-items: center;
  gap: 10px;
}
.vault-title-input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  color: inherit;
  font-size: 18px;
  font-weight: 600;
}
.vault-editor-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}
.vault-meta-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding-bottom: 8px;
  border-bottom: 1px solid var(--border-subtle, rgba(128, 128, 128, 0.15));
}
.vault-tags-input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  color: inherit;
  font-size: 12px;
}
.vault-cred-box {
  padding: 12px;
  border-radius: 10px;
  border: 1px solid var(--border-subtle, rgba(128, 128, 128, 0.2));
  background: rgba(99, 102, 241, 0.05);
}
.vault-cred-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 10px;
}
.vault-cred-full {
  grid-column: 1 / -1;
}
.vault-body-textarea {
  flex: 1;
  min-height: 240px;
  resize: none;
  border: none;
  outline: none;
  background: transparent;
  color: inherit;
  font-size: 14px;
  line-height: 1.7;
  font-family: inherit;
}
.vault-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 6px 11px;
  border-radius: 8px;
  border: 1px solid var(--border-subtle, rgba(128, 128, 128, 0.25));
  background: transparent;
  color: inherit;
  font-size: 13px;
  cursor: pointer;
}
.vault-btn:hover:not(:disabled) {
  background: rgba(128, 128, 128, 0.1);
}
.vault-btn:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}
.vault-btn.is-pinned {
  border-color: var(--accent-primary, #6366f1);
  color: var(--accent-primary, #6366f1);
}
.vault-btn-primary {
  background: var(--accent-primary, #6366f1);
  border-color: var(--accent-primary, #6366f1);
  color: #fff;
}
.vault-btn-primary:hover:not(:disabled) {
  filter: brightness(1.06);
  background: var(--accent-primary, #6366f1);
}
.vault-btn-danger {
  background: #ef4444;
  border-color: #ef4444;
  color: #fff;
}
.vault-btn-danger-ghost {
  color: #ef4444;
  border-color: rgba(239, 68, 68, 0.3);
}
.vault-btn-block {
  width: 100%;
  padding: 9px 14px;
}
.vault-link {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  border: none;
  background: transparent;
  color: var(--accent-primary, #6366f1);
  font-size: 12px;
  cursor: pointer;
  padding: 0;
}
.vault-muted {
  font-size: 12px;
  color: var(--text-secondary, #8c8c8c);
}
.vault-checkbox {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  cursor: pointer;
}
.vault-modal-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 6px;
}
@media (max-width: 820px) {
  .vault-split {
    grid-template-columns: 1fr;
  }
}
</style>
