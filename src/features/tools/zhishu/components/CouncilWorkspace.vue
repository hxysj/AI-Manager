<template>
  <main class="council-page" :class="{ 'record-preview': readOnly }">
    <header class="page-head">
      <WorkspacePresetToolbar v-if="!readOnly" :workspace="workspace" />
      <span v-else class="record-preview-title" :title="topic">{{
        topic
      }}</span>
      <div class="head-actions">
        <span class="workspace-pill blue">{{ status }}</span>
        <button
          v-if="!readOnly"
          type="button"
          class="workspace-btn small"
          :disabled="workspace.working || workspace.opening"
          @click="workspace.newSession"
        >
          <Plus :size="15" aria-hidden="true" />新议题
        </button>
      </div>
    </header>
    <div class="conversation">
      <p
        v-if="!readOnly && workspace.notice"
        class="workspace-notice"
        role="status"
      >
        {{ workspace.notice }}
      </p>
      <div class="council-layout">
        <CouncilHall
          class="council-hall-slot"
          :seats="seats"
          :active-seat="selectedOfficer"
          :topic="topic"
          :ready-models="workspace.readyModels"
          :can-switch-model="!readOnly && workspace.canSwitchCouncilModel"
          @select="
            selectedOfficer = $event
            tab = 'discussion'
          "
          @change-model="workspace.changeCouncilModel"
        />
        <section class="right-rail discussion-rail">
          <header class="rail-head" aria-label="查看会商内容">
            <button
              v-for="item in [
                { id: 'discussion', label: '讨论记录' },
                { id: 'decision', label: '议决书' }
              ]"
              :key="item.id"
              type="button"
              class="workspace-btn small"
              :aria-pressed="tab === item.id"
              @click="tab = item.id"
            >
              {{ item.label }}
            </button>
            <button
              v-if="tab === 'discussion' && selectedOfficer"
              type="button"
              class="workspace-btn small"
              @click="selectedOfficer = ''"
            >
              {{ names[selectedOfficer] }} · 显示全部
            </button>
          </header>
          <div
            v-if="tab === 'discussion'"
            class="rail-feed-body discussion-feed"
          >
            <p v-if="!discussion.length" class="empty-work">
              {{ session ? "暂无讨论记录" : "提交议题后，由中书令主持会商" }}
            </p>
            <details
              v-for="message in discussion"
              :key="message.id"
              class="discussion-entry"
              :data-kind="message.senderId === 'chair' ? 'host' : undefined"
              :aria-busy="!readOnly && message.status === 'running'"
            >
              <summary class="discussion-summary">
                <span>{{ names[message.senderId] }}</span>
                <span class="discussion-kind">{{
                  message.action
                    ? councilTools[message.action].label
                    : message.senderId === "user"
                      ? message.contextRefs
                        ? "退回复议"
                        : "议题"
                      : message.status === "done"
                        ? "官员回答"
                        : answerLabel(message.status)
                }}</span>
                <time class="discussion-time">{{
                  new Date(
                    message.completedAt || message.createdAt
                  ).toLocaleTimeString()
                }}</time>
                <span v-if="message.targets" class="discussion-target"
                  >→
                  {{ message.targets.map((id) => names[id]).join("、") }}</span
                >
              </summary>
              <div class="discussion-body">
                <p v-if="message.contextRefs" class="discussion-citation">
                  参考
                  {{
                    message.contextRefs
                      .map(
                        (id) =>
                          `#${id} ${names[messagesById.get(id)?.senderId]}`
                      )
                      .join("、")
                  }}
                </p>
                <p v-if="message.error" class="discussion-citation">
                  {{ message.error }}
                </p>
                <MarkdownContent
                  v-if="message.text"
                  :text="message.text"
                  disable-external-content
                />
                <button
                  v-if="message.text && !readOnly"
                  type="button"
                  class="workspace-btn small"
                  @click="workspace.copyAnswer(message.text)"
                >
                  复制正文
                </button>
              </div>
            </details>
          </div>
          <div v-else class="rail-feed-body discussion-feed">
            <article v-if="decision" class="decision-document">
              <header class="decision-head">
                <Stamp :size="19" aria-hidden="true" />中书令 · 议决书
              </header>
              <MarkdownContent :text="decision.text" disable-external-content />
              <p v-if="session.ruling?.note" class="discussion-citation">
                裁决意见 · {{ session.ruling.note }}
              </p>
            </article>
            <p v-else class="empty-work">中书令提交议决后在此查看</p>
            <details
              v-for="entry in previousDecisions"
              :key="entry.id"
              class="discussion-entry"
            >
              <summary class="discussion-summary">
                复议前的议决 · {{ new Date(entry.createdAt).toLocaleString() }}
              </summary>
              <div class="discussion-body">
                <MarkdownContent :text="entry.text" disable-external-content />
              </div>
            </details>
          </div>
        </section>
        <div
          v-if="!readOnly && session && !session.ruling"
          class="council-actions"
        >
          <template v-if="decision">
            <input
              v-model.trim="workspace.decisionNote"
              class="ruling-input"
              maxlength="2000"
              aria-label="裁决意见"
              placeholder="裁决意见"
            />
            <button
              type="button"
              class="workspace-btn small"
              :disabled="workspace.working"
              @click="workspace.ruleCouncil('revise')"
            >
              退回复议
            </button>
            <button
              type="button"
              class="workspace-btn small"
              :disabled="workspace.working"
              @click="workspace.ruleCouncil('rejected')"
            >
              驳回并归档
            </button>
            <button
              type="button"
              class="workspace-btn small primary"
              :disabled="workspace.working"
              @click="workspace.ruleCouncil('approved')"
            >
              批准并归档
            </button>
          </template>
          <button
            v-else-if="workspace.councilWorking"
            type="button"
            class="workspace-btn small"
            @click="workspace.stopAll"
          >
            暂停议事
          </button>
          <button
            v-else
            type="button"
            class="workspace-btn small primary"
            :disabled="workspace.working || !workspace.connected"
            @click="workspace.continueCouncil"
          >
            继续议事
          </button>
        </div>
        <WorkspaceComposer
          v-else-if="!readOnly && !session"
          :workspace="workspace"
        />
      </div>
    </div>
  </main>
</template>

<script setup>
import { computed, ref, watch } from "vue"
import { Plus, Stamp } from "lucide-vue-next"
import { councilRoles, councilTools } from "../council"
import { answerLabel, modelName, statusLabel } from "../models"
import MarkdownContent from "@/components/MarkdownContent.vue"
import WorkspacePresetToolbar from "./WorkspacePresetToolbar.vue"
import WorkspaceComposer from "./WorkspaceComposer.vue"
import CouncilHall from "./CouncilHall.vue"

const props = defineProps({
  workspace: { type: Object, required: true },
  record: Object
})
const readOnly = computed(() => Boolean(props.record))
const session = computed(() => props.record?.council || props.workspace.council)
const topic = computed(
  () => session.value?.messages[0].text || props.workspace.question
)
const names = {
  user: "皇帝",
  ...Object.fromEntries(councilRoles.map((role) => [role.id, role.name]))
}
const tab = ref("discussion")
const selectedOfficer = ref("")
const messages = computed(() => session.value?.messages || [])
const messagesById = computed(
  () => new Map(messages.value.map((message) => [message.id, message]))
)
const decision = computed(() =>
  messages.value.at(-1)?.action === "finish_deliberation"
    ? messages.value.at(-1)
    : null
)
const previousDecisions = computed(() =>
  messages.value.filter(
    (message) =>
      message.action === "finish_deliberation" && message !== decision.value
  )
)
const discussion = computed(() =>
  messages.value
    .filter(
      (message) =>
        message.action !== "finish_deliberation" &&
        (!selectedOfficer.value ||
          message.senderId === selectedOfficer.value ||
          message.targets?.includes(selectedOfficer.value))
    )
    .sort(
      (a, b) => (a.completedAt || a.createdAt) - (b.completedAt || b.createdAt)
    )
)
const status = computed(() => {
  if (!session.value) return "待提交议题"
  if (session.value.ruling)
    return session.value.ruling.verdict === "approved" ? "已批准" : "已驳回"
  if (decision.value) return "待裁决"
  if (readOnly.value) return "议事记录"
  return props.workspace.councilWorking ? "会商中" : "待继续"
})
const seats = computed(() =>
  (readOnly.value ? session.value.members : props.workspace.scopeMembers).map(
    (member) => {
      const latest = messages.value.findLast(
        (message) => message.senderId === member.role
      )
      const speaking =
        !readOnly.value &&
        props.workspace.councilWorking &&
        latest?.status === "running"
      return {
        ...member,
        id: member.role,
        name: names[member.role],
        model: modelName(member.provider),
        status: readOnly.value
          ? "历史记录"
          : statusLabel(props.workspace.memberStatus(member)),
        speaking,
        activity: speaking
          ? member.role === "chair"
            ? "主持中"
            : "正在回答"
          : latest?.status === "done"
            ? "已发言"
            : "待命"
      }
    }
  )
)

// 新议题清除席位筛选，中书令提交议决后自动打开议决书。
watch(
  () => session.value,
  () => {
    selectedOfficer.value = ""
  }
)
watch(
  decision,
  (value) => {
    tab.value = value ? "decision" : "discussion"
  },
  { immediate: true }
)
</script>

<style scoped lang="less">
.council-page {
  &.record-preview {
    display: flex;
    min-width: 0;
    min-height: 0;
    flex: 1;
    flex-direction: column;
  }
  .page-head {
    min-height: 50px;
    padding: 4px 12px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    border-bottom: 1px solid var(--line);
    background: var(--surface);
    flex-shrink: 0;
    .head-actions {
      display: flex;
      align-items: center;
      gap: 8px;
      margin-inline-start: auto;
    }
    .record-preview-title {
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
  }
  .conversation {
    min-height: 0;
    flex: 1;
    padding: 8px 14px 10px;
    display: flex;
    flex-direction: column;
    gap: 8px;
    overflow: hidden;
    .council-layout {
      display: grid;
      gap: 10px;
      min-height: 0;
      flex: 1;
      grid-template: "hall feed" minmax(0, 1fr) "composer feed" auto / minmax(
          0,
          min(64%, 520px)
        ) minmax(270px, 1fr);
      .council-hall-slot {
        grid-area: hall;
      }
      .hall-composer,
      .council-actions {
        grid-area: composer;
      }
      .council-actions {
        display: flex;
        flex-wrap: wrap;
        align-items: center;
        gap: 6px;
        padding: 8px;
        border: 1px solid var(--line);
        border-radius: 8px;
        .ruling-input {
          flex-basis: 100%;
          padding: 6px;
          border: 1px solid var(--line-strong);
          border-radius: 6px;
          background: var(--surface);
          color: inherit;
          font: inherit;
        }
      }
      .right-rail {
        grid-area: feed;
        display: flex;
        flex-direction: column;
        min-width: 0;
        min-height: 0;
        border: 1px solid var(--line);
        border-radius: 12px;
        overflow: hidden;
        background: var(--surface-2);
        .rail-head {
          display: flex;
          align-items: center;
          flex-wrap: wrap;
          gap: 6px;
          padding: 9px 12px;
          border-bottom: 1px solid var(--line);
          .workspace-btn[aria-pressed="true"] {
            background: var(--blue-soft);
            color: var(--blue);
          }
        }
        .rail-feed-body {
          flex: 1;
          min-height: 0;
          overflow-y: auto;
          padding: 10px 11px;
          .empty-work {
            color: var(--muted);
            text-align: center;
          }
        }
        &.discussion-rail {
          .rail-head .discussion-tabs {
            margin-inline-start: 0;
          }
          .discussion-feed {
            gap: 0;
            .discussion-entry {
              border-bottom: 1px solid var(--line);
              background: var(--surface);
              &[data-kind="host"] {
                border-inline-start: 2px solid var(--blue);
              }
              .discussion-summary {
                padding: 9px 10px;
                cursor: pointer;
                overflow-wrap: anywhere;
                .discussion-time {
                  float: inline-end;
                  color: var(--muted);
                  font-size: 12px;
                }
                .discussion-target {
                  display: block;
                  margin-inline-start: 16px;
                  color: var(--text-2);
                  font-size: 13px;
                }
              }
              .discussion-body {
                padding: 0 12px 10px 24px;
                overflow-wrap: anywhere;
              }
            }
            .decision-document {
              padding: 12px;
              background: var(--surface);
              border: 1px solid var(--line);
              border-top: 2px solid var(--amber);
              border-radius: 8px;
              overflow-wrap: anywhere;
              .decision-head {
                display: flex;
                align-items: center;
                gap: 6px;
                margin-bottom: 10px;
              }
            }
            .discussion-kind {
              margin-inline-start: 6px;
              color: var(--blue);
              font-size: 13px;
            }
            .discussion-citation {
              color: var(--text-2);
              font-size: 13px;
              margin: 4px 0;
            }
          }
        }
      }
    }
  }
}
</style>
