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

    <div class="skill-card-body">
      <div class="skill-card-header">
        <div class="skill-card-title-row">
          <h3 class="skill-card-title">{{ skill.name }}</h3>
          <span
            v-if="skill.status === 'broken-link' || skill.status === 'disabled'"
            :class="['skill-card-status', `skill-card-status-${skill.status}`]"
          >
            {{ formatStatusLabel(skill.status) }}
          </span>
          <span v-if="groupName" class="skill-card-group">{{ groupName }}</span>
          <span
            v-if="skill.repoName && skill.repoName !== 'Managed'"
            class="skill-card-repo"
            >{{ skill.repoName }}</span
          >
        </div>

        <div class="skill-card-tools" @click.stop>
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
            <Power v-if="skill.disabled" :size="14" />
            <PowerOff v-else :size="14" />
          </button>
          <button
            class="skill-card-tool-btn"
            type="button"
            title="打开源目录"
            aria-label="打开源目录"
            @click="$emit('open-source', skill)"
          >
            <FolderOpen :size="14" />
          </button>
        </div>
      </div>

      <p
        class="skill-card-description"
        :title="skill.description || '未提供描述，点击查看详情。'"
      >
        {{ skill.description || "未提供描述，点击查看详情。" }}
      </p>

      <div class="skill-card-footer">
        <div
          class="skill-card-targets"
          role="group"
          aria-label="目标 CLI 安装状态"
          @click.stop
        >
          <button
            v-for="cli in cliTargets"
            :key="cli.id"
            :class="[
              'skill-card-target-pill',
              `skill-card-target-pill-${cliState(cli)}`
            ]"
            type="button"
            :title="`${cli.name}：${formatStatusLabel(cliState(cli))}${targetActionHint(cli)}${sharedHint(cli)}`"
            :disabled="
              skill.disabled || !cli.skillsPath || cliState(cli) === 'disabled'
            "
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
            <Link2
              v-if="cli.isSharedSkillsDir"
              class="skill-card-target-shared"
              :size="10"
              aria-hidden="true"
            />
            <AlertCircle
              v-if="cliState(cli) === 'broken-link'"
              class="skill-card-target-badge"
              :size="11"
            />
          </button>
        </div>

        <div class="skill-card-meta">
          <template v-if="skill.tags?.length">
            <span
              v-for="tag in skill.tags.slice(0, 2)"
              :key="tag"
              class="skill-card-tag"
            >
              #{{ tag }}
            </span>
          </template>
          <span class="skill-card-entry">{{ skill.entry }}</span>
          <span class="skill-card-dot" aria-hidden="true">·</span>
          <span>{{ formatDateTime(skill.updatedAt) }}</span>
        </div>
      </div>
    </div>
  </article>
</template>

<script setup>
import {
  AlertCircle,
  FolderOpen,
  Link2,
  Power,
  PowerOff
} from "lucide-vue-next"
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
    "claude-desktop": "Desktop",
    workbuddy: "WorkBuddy",
    "workbuddy-ai": "WB AI",
    antigravity: "AGY",
    "antigravity-cli": "AGY CLI",
    "antigravity-legacy": "AGY 旧版"
  }
  return map[cli.id] || cli.name
}

function sharedHint(cli) {
  if (!cli.isSharedSkillsDir || !cli.sharedWithNames?.length) return ""
  return ` · 与 ${cli.sharedWithNames.join("、")} 共享目录`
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
  gap: 12px;
  align-items: flex-start;
  padding: 12px 16px;
  border-bottom: 1px solid var(--color-line);
  background: var(--color-panel);
  cursor: pointer;
  transition: background-color 0.16s ease;

  &:last-child {
    border-bottom: 0;
  }

  &:hover {
    background: color-mix(
      in srgb,
      var(--color-panel-soft) 72%,
      var(--color-panel)
    );
  }

  &--selected {
    background: color-mix(
      in srgb,
      var(--color-primary-soft) 68%,
      var(--color-panel)
    );

    &:hover {
      background: color-mix(
        in srgb,
        var(--color-primary-soft) 88%,
        var(--color-panel)
      );
    }
  }

  &--disabled {
    .skill-card-avatar,
    .skill-card-title,
    .skill-card-description {
      opacity: 0.58;
    }
  }

  .skill-card-check {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    margin-top: 9px;
    padding: 2px;
    cursor: pointer;
  }

  .skill-card-check-input {
    width: 15px;
    height: 15px;
    accent-color: var(--color-primary);
    cursor: pointer;
  }

  .skill-card-avatar {
    display: grid;
    flex: none;
    width: 36px;
    height: 36px;
    margin-top: 1px;
    place-items: center;
    border: 1px solid var(--color-line);
    border-radius: 9px;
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

  .skill-card-body {
    display: flex;
    min-width: 0;
    flex: 1;
    flex-direction: column;
    gap: 5px;
  }

  .skill-card-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-width: 0;
  }

  .skill-card-title-row {
    display: flex;
    align-items: center;
    gap: 7px;
    min-width: 0;
    flex: 1;
    flex-wrap: wrap;
    line-height: 1.2;
  }

  .skill-card-title {
    display: inline-flex;
    align-items: center;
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
    padding: 3px 8px;
    border-radius: 999px;
    font-size: var(--font-size-xs);
    line-height: 1;
    white-space: nowrap;
  }

  .skill-card-repo {
    padding: 0 2px;
    border: 0;
    background: transparent;
    color: var(--color-text-muted);
    font-weight: 400;
    line-height: 1.25;
  }

  .skill-card-group {
    border: 1px solid color-mix(in srgb, var(--color-primary) 24%, transparent);
    background: color-mix(in srgb, var(--color-primary) 9%, var(--color-panel));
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
    border: 1px solid var(--color-line);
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
    border: 1px solid var(--color-line);
    background: var(--color-panel-soft);
    color: var(--color-text-muted);
    font-weight: 500;
  }

  .skill-card-description {
    overflow: hidden;
    margin: 0;
    color: color-mix(in srgb, var(--color-text) 76%, transparent);
    font-size: var(--font-size-sm);
    line-height: 1.45;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .skill-card-footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px 14px;
    flex-wrap: wrap;
    margin-top: 2px;
  }

  .skill-card-targets {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 5px;
    min-width: 0;
  }

  .skill-card-target-pill {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 4px;
    padding: 4px 7px;
    border: 1px solid var(--color-line);
    border-radius: 6px;
    background: var(--color-panel);
    color: var(--color-text-muted);
    font: inherit;
    font-size: 11px;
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
      opacity: 0.5;
    }
  }

  .skill-card-target-pill-disabled {
    border-style: dashed;
    border-color: var(--color-line);
    background: var(--color-panel-soft);
    color: var(--color-text-soft);

    .skill-card-target-icon {
      filter: grayscale(1);
      opacity: 0.45;
    }
  }

  .skill-card-target-pill-installed {
    border-color: color-mix(in srgb, var(--color-success) 38%, transparent);
    background: color-mix(
      in srgb,
      var(--color-success) 10%,
      var(--color-panel)
    );
    color: var(--color-success);

    &:hover:not(:disabled) {
      border-color: var(--color-success);
      background: color-mix(
        in srgb,
        var(--color-success) 18%,
        var(--color-panel)
      );
      color: var(--color-success);
    }
  }

  .skill-card-target-pill-broken-link {
    border-color: color-mix(in srgb, var(--color-danger) 48%, transparent);
    background: color-mix(in srgb, var(--color-danger) 10%, var(--color-panel));
    color: var(--color-danger);

    &:hover:not(:disabled) {
      border-color: var(--color-danger);
      background: color-mix(
        in srgb,
        var(--color-danger) 18%,
        var(--color-panel)
      );
      color: var(--color-danger);
    }
  }

  .skill-card-target-pill-not-installed {
    border-color: var(--color-line);
    background: var(--color-panel-soft);
    color: var(--color-text-muted);

    .skill-card-target-icon {
      filter: grayscale(0.85);
      opacity: 0.6;
    }
  }

  .skill-card-target-icon {
    display: block;
    flex: none;
    width: 13px;
    height: 13px;
    object-fit: contain;
  }

  .skill-card-target-fallback {
    font-weight: 600;
  }

  .skill-card-target-name {
    display: inline-flex;
    align-items: center;
    line-height: 1;
    white-space: nowrap;
  }

  .skill-card-target-badge,
  .skill-card-target-shared {
    flex: none;
  }

  .skill-card-target-shared {
    opacity: 0.7;
  }

  .skill-card-meta {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    margin-left: auto;
    color: var(--color-text-muted);
    font-size: 11px;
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

  .skill-card-tools {
    display: flex;
    flex: none;
    align-items: center;
    gap: 4px;
  }

  .skill-card-tool-btn {
    display: inline-grid;
    width: 28px;
    height: 28px;
    place-items: center;
    border: 1px solid transparent;
    border-radius: 7px;
    background: transparent;
    color: var(--color-text-muted);
    cursor: pointer;
    transition:
      border-color 0.16s ease,
      background-color 0.16s ease,
      color 0.16s ease;

    &:hover {
      border-color: var(--color-line);
      background: var(--color-panel);
      color: var(--color-primary);
    }

    &--disable:hover {
      border-color: color-mix(in srgb, var(--color-danger) 35%, transparent);
      background: color-mix(
        in srgb,
        var(--color-danger) 10%,
        var(--color-panel)
      );
      color: var(--color-danger);
    }

    &--restore {
      border-color: color-mix(in srgb, var(--color-success) 45%, transparent);
      background: color-mix(
        in srgb,
        var(--color-success) 12%,
        var(--color-panel)
      );
      color: var(--color-success);
    }
  }
}
</style>
