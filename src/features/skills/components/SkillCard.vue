<template>
  <article
    class="skill-card"
    :class="{
      'skill-card--selected': selected,
      'skill-card--disabled': skill.disabled
    }"
    @click="$emit('select', skill)"
  >
    <label class="skill-card-check" @click.stop>
      <input
        class="skill-card-check-input"
        type="checkbox"
        :checked="selected"
        :aria-label="`选择 ${skill.name}`"
        @change="$emit('toggle-select', skill)"
      />
    </label>

    <div
      class="skill-card-avatar"
      :class="{ 'skill-card-avatar--custom': Boolean(skill.icon) }"
      aria-hidden="true"
    >
      <img
        v-if="skill.icon"
        class="skill-card-avatar-image"
        :src="toFileUrl(skill.icon)"
        :alt="skill.name"
      />
      <span v-else class="skill-card-avatar-text">{{
        iconLetters(skill.name)
      }}</span>
    </div>

    <div class="skill-card-main">
      <div class="skill-card-title-row">
        <h3 class="skill-card-title">{{ skill.name }}</h3>
        <span
          v-if="skill.status === 'broken-link' || skill.status === 'disabled'"
          :class="['skill-card-status', `skill-card-status-${skill.status}`]"
        >
          {{ formatStatusLabel(skill.status) }}
        </span>
        <span v-if="groupName" class="skill-card-group">{{ groupName }}</span>
        <span v-if="skill.repoName" class="skill-card-repo">{{
          skill.repoName
        }}</span>
      </div>

      <p class="skill-card-description">
        {{ skill.description || "未提供描述，点击查看详情。" }}
      </p>

      <div class="skill-card-meta">
        <span class="skill-card-entry">{{ skill.entry }}</span>
        <span class="skill-card-dot" aria-hidden="true">·</span>
        <span>{{ formatDateTime(skill.updatedAt) }}</span>
        <template v-if="skill.tags?.length">
          <span class="skill-card-dot" aria-hidden="true">·</span>
          <span
            v-for="tag in skill.tags.slice(0, 3)"
            :key="tag"
            class="skill-card-tag"
          >
            #{{ tag }}
          </span>
        </template>
      </div>
    </div>

    <div class="skill-card-right" @click.stop>
      <div
        class="skill-card-targets"
        role="group"
        aria-label="目标 CLI 安装状态"
      >
        <button
          v-for="cli in cliTargets"
          :key="cli.id"
          :class="[
            'skill-card-target-pill',
            `skill-card-target-pill-${cliState(cli)}`
          ]"
          type="button"
          :title="`${cli.name}：${formatStatusLabel(cliState(cli))}${targetActionHint(cli)}`"
          :disabled="skill.disabled || cliState(cli) === 'disabled'"
          @click="toggleCliSkill(cli)"
        >
          <AiIcon
            v-if="cli.icon"
            class="skill-card-target-icon"
            :name="cli.icon"
            :alt="`${cli.name} 图标`"
          />
          <span v-else class="skill-card-target-fallback">{{
            cli.name.slice(0, 1)
          }}</span>
          <span class="skill-card-target-name">{{ shortCliName(cli) }}</span>
          <AlertCircle
            v-if="cliState(cli) === 'broken-link'"
            class="skill-card-target-badge"
            :size="12"
          />
        </button>
      </div>

      <div class="skill-card-tools">
        <button
          :class="[
            'skill-card-tool-btn',
            skill.disabled
              ? 'skill-card-tool-btn--restore'
              : 'skill-card-tool-btn--disable'
          ]"
          type="button"
          :title="skill.disabled ? '恢复启用 Skill' : '禁用 Skill'"
          :aria-label="skill.disabled ? '恢复启用 Skill' : '禁用 Skill'"
          @click="
            $emit('set-enabled', {
              skillName: skill.name,
              enabled: skill.disabled
            })
          "
        >
          <Power v-if="skill.disabled" :size="15" />
          <PowerOff v-else :size="15" />
        </button>
        <button
          class="skill-card-tool-btn"
          type="button"
          title="打开源目录"
          aria-label="打开源目录"
          @click="$emit('open-source', skill)"
        >
          <FolderOpen :size="15" />
        </button>
      </div>
    </div>
  </article>
</template>

<script setup>
import { AlertCircle, FolderOpen, Power, PowerOff } from "lucide-vue-next"
import AiIcon from "@/components/AiIcon.vue"
import {
  formatDateTime,
  formatStatusLabel,
  iconLetters
} from "@/utils/formatters"

const props = defineProps({
  cliTargets: {
    type: Array,
    required: true
  },
  skill: {
    type: Object,
    required: true
  },
  selected: {
    type: Boolean,
    default: false
  },
  groupName: {
    type: String,
    default: ""
  }
})

const emit = defineEmits([
  "toggle-select",
  "select",
  "open-source",
  "install",
  "set-enabled",
  "uninstall"
])

function cliState(cli) {
  return props.skill.installStates?.[cli.id]?.state || "not-installed"
}

function shortCliName(cli) {
  const map = {
    codex: "Codex",
    claude: "Claude",
    "claude-desktop": "Desktop"
  }
  return map[cli.id] || cli.name
}

function targetActionHint(cli) {
  if (props.skill.disabled) return ""
  const state = cliState(cli)
  if (state === "installed") return "（点击卸载）"
  if (state === "broken-link") return "（点击修复重挂）"
  if (state === "not-installed") return "（点击安装）"
  return ""
}

function toggleCliSkill(cli) {
  if (props.skill.disabled) {
    return
  }

  const state = cliState(cli)
  const payload = {
    skillName: props.skill.name,
    targetId: cli.id
  }

  if (state === "installed") {
    emit("uninstall", payload)
    return
  }

  emit("install", payload)
}

function toFileUrl(value) {
  return encodeURI(`file:///${String(value).replace(/\\/g, "/")}`)
}
</script>

<style scoped lang="less">
.skill-card {
  display: flex;
  gap: 14px;
  align-items: center;
  padding: 13px 16px;
  border-bottom: 1px solid var(--color-line);
  background: var(--color-panel);
  cursor: pointer;
  transition:
    background-color 0.16s ease,
    border-color 0.16s ease;

  &:last-child {
    border-bottom: 0;
  }

  &:hover {
    background: var(--color-panel-soft);
  }

  &--selected {
    background: color-mix(
      in srgb,
      var(--color-primary-soft) 72%,
      var(--color-panel)
    );

    &:hover {
      background: var(--color-primary-soft);
    }
  }

  &--disabled {
    .skill-card-avatar,
    .skill-card-title,
    .skill-card-description {
      opacity: 0.62;
    }
  }

  .skill-card-check {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    padding: 4px;
    cursor: pointer;
  }

  .skill-card-check-input {
    width: 16px;
    height: 16px;
    accent-color: var(--color-primary);
    cursor: pointer;
  }

  .skill-card-avatar {
    display: grid;
    flex: none;
    width: 40px;
    height: 40px;
    place-items: center;
    border: 1px solid var(--color-line-strong);
    border-radius: 10px;
    background: var(--color-panel-soft);
    color: var(--color-text);
    font-size: var(--font-size-xs);
    font-weight: 700;
    letter-spacing: 0.04em;
    overflow: hidden;

    &--custom {
      background: var(--color-panel);
    }
  }

  .skill-card-avatar-image {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .skill-card-main {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 5px;
  }

  .skill-card-title-row {
    display: flex;
    align-items: center;
    gap: 7px;
    flex-wrap: wrap;
  }

  .skill-card-title {
    margin: 0;
    color: var(--color-text);
    font-size: var(--font-size-base);
    font-weight: 600;
    line-height: 1.25;
  }

  .skill-card-repo,
  .skill-card-status,
  .skill-card-group {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    height: 20px;
    padding: 0 8px;
    border-radius: 999px;
    font-size: var(--font-size-xs);
    line-height: 1;
  }

  .skill-card-repo {
    padding: 0 2px;
    border: 0;
    background: transparent;
    color: var(--color-text-muted);
    font-weight: 500;
  }

  .skill-card-group {
    border: 1px solid color-mix(in srgb, var(--color-primary) 28%, transparent);
    background: color-mix(
      in srgb,
      var(--color-primary) 11%,
      var(--color-panel)
    );
    color: var(--color-primary);
    font-weight: 500;
  }

  .skill-card-status-installed {
    border: 1px solid color-mix(in srgb, var(--color-success) 38%, transparent);
    background: color-mix(
      in srgb,
      var(--color-success) 12%,
      var(--color-panel)
    );
    color: var(--color-success);
    font-weight: 500;
  }

  .skill-card-status-not-installed {
    border: 1px solid var(--color-line-strong);
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
  }

  .skill-card-status-broken-link {
    border: 1px solid color-mix(in srgb, var(--color-danger) 42%, transparent);
    background: color-mix(in srgb, var(--color-danger) 12%, var(--color-panel));
    color: var(--color-danger);
    font-weight: 500;
  }

  .skill-card-status-disabled {
    border: 1px solid var(--color-line-strong);
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
    font-weight: 500;
  }

  .skill-card-description {
    display: -webkit-box;
    overflow: hidden;
    margin: 0;
    color: color-mix(in srgb, var(--color-text) 78%, transparent);
    font-size: var(--font-size-sm);
    line-height: 1.45;
    -webkit-line-clamp: 2;
    -webkit-box-orient: vertical;
  }

  .skill-card-meta {
    display: flex;
    align-items: center;
    gap: 6px;
    overflow: hidden;
    color: var(--color-text-muted);
    font-size: var(--font-size-xs);
    white-space: nowrap;
  }

  .skill-card-entry {
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  }

  .skill-card-tag {
    padding: 1px 6px;
    border: 1px solid var(--color-line);
    border-radius: 4px;
    background: var(--color-panel-soft);
    color: var(--color-text);
  }

  .skill-card-right {
    display: flex;
    flex: none;
    align-items: center;
    gap: 10px;
  }

  .skill-card-targets {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .skill-card-target-pill {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 10px;
    border: 1px solid var(--color-line-strong);
    border-radius: 999px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    font: inherit;
    font-size: var(--font-size-xs);
    font-weight: 500;
    line-height: 1;
    cursor: pointer;
    transition:
      border-color 0.16s ease,
      background-color 0.16s ease,
      color 0.16s ease;

    &:hover:not(:disabled) {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &:disabled {
      cursor: not-allowed;
      opacity: 0.45;
    }
  }

  .skill-card-target-pill-installed {
    border-color: color-mix(in srgb, var(--color-success) 55%, transparent);
    background: color-mix(
      in srgb,
      var(--color-success) 14%,
      var(--color-panel)
    );
    color: var(--color-success);

    &:hover:not(:disabled) {
      border-color: var(--color-success);
      background: color-mix(
        in srgb,
        var(--color-success) 20%,
        var(--color-panel)
      );
      color: var(--color-success);
    }
  }

  .skill-card-target-pill-broken-link {
    border-color: color-mix(in srgb, var(--color-danger) 55%, transparent);
    background: color-mix(in srgb, var(--color-danger) 14%, var(--color-panel));
    color: var(--color-danger);

    &:hover:not(:disabled) {
      border-color: var(--color-danger);
      background: color-mix(
        in srgb,
        var(--color-danger) 20%,
        var(--color-panel)
      );
      color: var(--color-danger);
    }
  }

  .skill-card-target-pill-not-installed {
    border-color: var(--color-line-strong);
    background: var(--color-panel-soft);
    color: var(--color-text-muted);

    .skill-card-target-icon {
      filter: grayscale(0.8);
      opacity: 0.65;
    }
  }

  .skill-card-target-icon {
    display: block;
    flex: none;
    width: 14px;
    height: 14px;
    object-fit: contain;
  }

  .skill-card-target-fallback {
    font-weight: 600;
  }

  .skill-card-target-name {
    line-height: 1;
  }

  .skill-card-target-badge {
    flex: none;
  }

  .skill-card-tools {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-left: 8px;
    border-left: 1px solid var(--color-line-strong);
  }

  .skill-card-tool-btn {
    display: inline-grid;
    width: 30px;
    height: 30px;
    place-items: center;
    border: 1px solid var(--color-line-strong);
    border-radius: 8px;
    background: var(--color-panel);
    color: var(--color-text);
    cursor: pointer;
    transition:
      border-color 0.16s ease,
      background-color 0.16s ease,
      color 0.16s ease;

    &:hover {
      border-color: var(--color-primary);
      background: var(--color-primary-soft);
      color: var(--color-primary);
    }

    &--disable:hover {
      border-color: var(--color-danger);
      background: color-mix(
        in srgb,
        var(--color-danger) 12%,
        var(--color-panel)
      );
      color: var(--color-danger);
    }

    &--restore {
      border-color: color-mix(in srgb, var(--color-success) 55%, transparent);
      background: color-mix(
        in srgb,
        var(--color-success) 14%,
        var(--color-panel)
      );
      color: var(--color-success);
    }
  }
}
</style>
