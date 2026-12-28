<template>
  <div>
    <LoginModal
      :visible="loginVisible"
      :domain="loginDomain"
      :target-account-id="loginTargetId"
      @close="$emit('close-login')"
      @success="$emit('accounts-changed')"
    />

    <QuotaDrawer
      :visible="Boolean(quotaAccount)"
      :account="quotaAccount"
      @close="$emit('close-quota')"
    />

    <AccountCheckinModal
      :visible="Boolean(checkinAccount)"
      :account="checkinAccount"
      @close="$emit('close-checkin')"
      @changed="$emit('accounts-changed')"
    />

    <BaseModal
      v-if="tagsAccount"
      title="编辑 WorkBuddy 账号标签"
      :description="tagsAccount.nickname || tagsAccount.email || tagsAccount.id"
      width="420px"
      @close="$emit('close-tags')"
    >
      <div class="wb-form">
        <label class="wb-field">
          <span>标签（多个用逗号分隔）</span>
          <input
            v-model="tagsText"
            class="wb-input"
            type="text"
            placeholder="例如：主力, 个人, 签到"
          />
        </label>
        <footer class="wb-footer">
          <button class="wb-btn" type="button" @click="$emit('close-tags')">
            取消
          </button>
          <button
            class="wb-btn wb-btn--primary"
            type="button"
            :disabled="savingTags"
            @click="saveTags"
          >
            {{ savingTags ? "保存中…" : "保存" }}
          </button>
        </footer>
      </div>
    </BaseModal>
  </div>
</template>

<script setup>
import { ref, watch } from "vue"
import BaseModal from "@/components/BaseModal.vue"
import { workbuddyApi } from "@/api"
import { createMessage } from "@/utils/message"
import AccountCheckinModal from "./AccountCheckinModal.vue"
import LoginModal from "./LoginModal.vue"
import QuotaDrawer from "./QuotaDrawer.vue"

const props = defineProps({
  loginVisible: { type: Boolean, default: false },
  loginDomain: { type: String, default: "workbuddy" },
  loginTargetId: { type: String, default: "" },
  quotaAccount: { type: Object, default: null },
  checkinAccount: { type: Object, default: null },
  tagsAccount: { type: Object, default: null }
})

const emit = defineEmits([
  "close-login",
  "close-quota",
  "close-checkin",
  "close-tags",
  "accounts-changed"
])

const savingTags = ref(false)
const tagsText = ref("")

watch(
  () => props.tagsAccount,
  (acc) => {
    tagsText.value = acc ? (acc.tags || []).join(", ") : ""
  }
)

async function saveTags() {
  if (!props.tagsAccount) return
  savingTags.value = true
  try {
    const tags = tagsText.value
      .split(/[,，]/)
      .map((s) => s.trim())
      .filter(Boolean)
    await workbuddyApi.updateTags(props.tagsAccount.id, tags)
    emit("accounts-changed")
    emit("close-tags")
    createMessage.success("标签已更新")
  } catch (err) {
    createMessage.error(err?.message || String(err))
  } finally {
    savingTags.value = false
  }
}
</script>

<style scoped lang="less">
.wb-form {
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.wb-field {
  display: flex;
  flex-direction: column;
  gap: 5px;

  span {
    font-size: 12px;
    color: var(--color-text-muted);
    font-weight: 500;
  }
}

.wb-input {
  height: 36px;
  padding: 0 11px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  font-size: 13px;
  outline: none;

  &:focus {
    border-color: var(--color-primary);
    box-shadow: 0 0 0 3px var(--color-primary-soft);
  }
}

.wb-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding-top: 12px;
  margin-top: 4px;
  border-top: 1px solid var(--color-line);
}

.wb-btn {
  height: 34px;
  padding: 0 14px;
  border: 1px solid var(--color-line);
  border-radius: 8px;
  background: var(--color-panel);
  color: var(--color-text);
  font-size: 13px;
  font-weight: 500;
  cursor: pointer;

  &:hover:not(:disabled) {
    background: var(--color-panel-soft);
  }

  &--primary {
    border-color: var(--color-primary-solid);
    background: var(--color-primary-solid);
    color: #fff;
  }

  &:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
}
</style>
