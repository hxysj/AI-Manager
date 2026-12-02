<template>
  <section class="assistant-capabilities">
    <nav class="assistant-capability-tabs" aria-label="助手能力管理">
      <button
        v-for="item in tabs"
        :key="item.id"
        class="assistant-capability-tab"
        :class="{ 'assistant-capability-active': tab === item.id }"
        type="button"
        :aria-pressed="tab === item.id"
        @click="tab = item.id"
      >
        {{ item.label }}
      </button>
    </nav>
    <div class="assistant-capability-content">
      <p v-if="error" class="assistant-capability-error" role="alert">
        {{ error }}
      </p>
      <p v-if="loading" class="assistant-capability-hint">正在加载…</p>
      <template v-if="tab === 'tools'">
        <p class="assistant-capability-hint">
          按能力模块管理模型可调用的工具，修改从下一轮对话生效。配置读取会过滤认证信息。
        </p>
        <section
          v-for="module in modules"
          :key="module"
          class="assistant-tool-module"
        >
          <h3 class="assistant-tool-module-title">{{ module }}</h3>
          <label
            v-for="tool in catalog.tools.filter(
              (item) => item.module === module
            )"
            :key="tool.id"
            class="assistant-capability-row"
          >
            <span class="assistant-capability-info"
              ><span class="assistant-capability-name">{{ tool.name }}</span
              ><code class="assistant-capability-id">{{ tool.id }}</code
              ><span class="assistant-capability-hint">{{
                tool.description
              }}</span></span
            >
            <input
              type="checkbox"
              :aria-label="'启用工具 ' + tool.name"
              :checked="
                !(settings.disabledTools || []).includes(tool.id) &&
                !(tool.id.startsWith('app_') && businessToolsDisabled)
              "
              :disabled="
                busy ||
                saving ||
                (tool.id.startsWith('app_') && businessToolsDisabled)
              "
              @change="toggleTool(tool.id, $event.target.checked)"
            />
          </label>
        </section>
      </template>
      <template v-else-if="tab === 'software'">
        <article
          v-for="skill in catalog.softwareSkills || []"
          :key="skill.id"
          class="assistant-capability-row"
        >
          <span class="assistant-capability-info"
            ><span class="assistant-capability-name">{{ skill.name }}</span
            ><span class="assistant-capability-hint">{{
              skill.description
            }}</span
            ><span class="assistant-capability-hint">{{
              skill.disabled ? "软件中已停用" : "软件中已启用"
            }}</span></span
          >
        </article>
        <p
          v-if="!loading && !catalog.softwareSkills?.length"
          class="assistant-capability-hint"
        >
          软件中还没有 Skills。
        </p>
      </template>
      <template v-else>
        <div class="assistant-capability-actions">
          <button
            class="assistant-capability-button"
            type="button"
            :disabled="busy || saving"
            @click="editSkill()"
          >
            <Plus :size="14" />新建技能</button
          ><button
            class="assistant-capability-button"
            type="button"
            :disabled="busy || saving"
            @click="importSkill('directory')"
          >
            <Upload :size="14" />导入目录
          </button>
          <button
            class="assistant-capability-button"
            type="button"
            :disabled="busy || saving"
            @click="importSkill('zip')"
          >
            <Upload :size="14" />导入 ZIP
          </button>
        </div>
        <form
          v-if="editing"
          class="assistant-skill-editor"
          @submit.prevent="saveSkill"
        >
          <label v-if="!editing.directory" class="assistant-skill-field"
            ><span>技能名称</span
            ><input
              v-model.trim="editing.name"
              aria-label="技能名称"
              maxlength="100"
              required
          /></label>
          <label v-if="!editing.directory" class="assistant-skill-field"
            ><span>用途说明</span
            ><input
              v-model.trim="editing.description"
              aria-label="技能用途"
              maxlength="500"
          /></label>
          <label class="assistant-skill-field"
            ><span>{{ editing.directory ? "SKILL.md" : "技能指令" }}</span
            ><textarea
              v-model="editing.instructions"
              aria-label="技能指令"
              rows="9"
              maxlength="16000"
              required
            ></textarea>
          </label>
          <div class="assistant-capability-actions">
            <button
              class="assistant-capability-button"
              type="button"
              :disabled="saving"
              @click="editing = null"
            >
              取消</button
            ><button
              class="assistant-capability-button"
              :disabled="
                busy || saving || !editing.name || !editing.instructions.trim()
              "
            >
              {{ saving ? "保存中…" : "保存技能" }}
            </button>
          </div>
        </form>
        <article
          v-for="skill in listedSkills"
          :key="skill.id"
          class="assistant-capability-row"
        >
          <span class="assistant-capability-info"
            ><span class="assistant-capability-name">{{ skill.name }}</span
            ><span class="assistant-capability-hint">{{
              skill.description || "未填写用途说明"
            }}</span
            ><span v-if="skill.builtin" class="assistant-capability-hint"
              >内置 Skill</span
            ></span
          >
          <input
            v-if="!skill.builtin"
            type="checkbox"
            :aria-label="'启用技能 ' + skill.name"
            :checked="skill.enabled !== false"
            :disabled="busy || saving"
            @change="
              savePatch({
                skills: settings.skills.map((item) =>
                  item.id === skill.id
                    ? { ...item, enabled: $event.target.checked }
                    : item
                )
              })
            "
          />
          <button
            v-if="skill.builtin || !skill.instructions"
            class="assistant-capability-button"
            type="button"
            :aria-label="'打开目录 ' + skill.name"
            @click="openSkillFolder(skill)"
          >
            打开目录
          </button>
          <button
            v-if="!skill.builtin"
            class="assistant-capability-icon"
            type="button"
            :aria-label="'编辑技能 ' + skill.name"
            :disabled="busy || saving"
            @click="editSkill(skill)"
          >
            <Pencil :size="15" />
          </button>
          <button
            v-if="!skill.builtin"
            class="assistant-capability-icon"
            type="button"
            :aria-label="'删除技能 ' + skill.name"
            :disabled="busy || saving"
            @click="
              savePatch({
                skills: settings.skills.filter((item) => item.id !== skill.id)
              })
            "
          >
            <Trash2 :size="15" />
          </button>
        </article>
        <p
          v-if="!listedSkills.length && !editing"
          class="assistant-capability-hint"
        >
          还没有助手技能，添加常用工作流程即可开始。
        </p>
      </template>
    </div>
  </section>
</template>
<script setup>
import { computed, onBeforeUnmount, onMounted, ref } from "vue"
import { Pencil, Plus, Trash2, Upload } from "lucide-vue-next"
import { assistantApi, settingsApi, systemApi } from "@/api"
const props = defineProps({
  settings: { type: Object, required: true },
  busy: Boolean
})
const emit = defineEmits(["change"])
const tab = ref("skills")
const tabs = [
  { id: "skills", label: "助手 Skills" },
  { id: "software", label: "软件 Skills" },
  { id: "tools", label: "工具管理" }
]
const catalog = ref({ tools: [], softwareSkills: [] })
const listedSkills = computed(() => [
  ...(catalog.value.builtinSkills || []),
  ...(props.settings.skills || [])
])
const businessToolsDisabled = computed(() =>
  props.settings.disabledTools?.includes("call_app_api")
)
const modules = computed(() => [
  ...new Set(catalog.value.tools.map((tool) => tool.module))
])
const loading = ref(false)
const saving = ref(false)
const error = ref("")
const editing = ref(null)
let disposed = false
// 仅保存当前管理项，保留模型、公共记忆和其他助手配置。
async function savePatch(patch) {
  if (props.busy || saving.value) return false
  saving.value = true
  error.value = ""
  try {
    await settingsApi.saveSettings({
      agents: { assistant: patch }
    })
    if (!disposed) emit("change", { ...props.settings, ...patch })
    return true
  } catch (failure) {
    if (!disposed) error.value = failure.message || String(failure)
    return false
  } finally {
    saving.value = false
  }
}
function toggleTool(id, enabled) {
  return savePatch({
    disabledTools: enabled
      ? (props.settings.disabledTools || []).filter((item) => item !== id)
      : [...new Set([...(props.settings.disabledTools || []), id])]
  })
}
async function editSkill(skill) {
  if (!skill || skill.instructions) {
    editing.value = skill
      ? { ...skill }
      : {
          id: crypto.randomUUID(),
          name: "",
          description: "",
          instructions: "",
          enabled: true
        }
    return
  }
  saving.value = true
  error.value = ""
  try {
    const result = await assistantApi.readSkill(skill.id)
    if (result.hasMore) throw new Error("请通过「打开目录」编辑较长的 SKILL.md")
    if (!disposed)
      editing.value = {
        ...skill,
        instructions: result.instructions,
        directory: true
      }
  } catch (failure) {
    if (!disposed) error.value = failure.message || String(failure)
  } finally {
    saving.value = false
  }
}
async function saveSkill() {
  if (!editing.value?.name || !editing.value.instructions.trim()) return
  const existing = props.settings.skills || []
  if (
    existing.length >= 32 &&
    !existing.some((skill) => skill.id === editing.value.id)
  ) {
    error.value = "助手最多保存 32 个技能"
    return
  }
  let skill
  saving.value = true
  error.value = ""
  try {
    const { id, name, description, instructions, enabled } = editing.value
    skill = {
      ...(await assistantApi.saveSkill({
        id,
        name,
        description,
        instructions
      })),
      enabled
    }
  } catch (failure) {
    if (!disposed) error.value = failure.message || String(failure)
    return
  } finally {
    saving.value = false
  }
  if (disposed) return
  if (
    await savePatch({
      skills: existing.some((item) => item.id === skill.id)
        ? existing.map((item) => (item.id === skill.id ? skill : item))
        : [...existing, skill]
    })
  )
    editing.value = null
}
async function importSkill(kind) {
  const existing = props.settings.skills || []
  if (existing.length >= 32) {
    error.value = "助手最多保存 32 个技能"
    return
  }
  saving.value = true
  error.value = ""
  let imported
  try {
    const path =
      kind === "zip"
        ? await systemApi.selectFile({
            title: "选择 Skill 压缩包",
            filters: [{ name: "ZIP", extensions: ["zip"] }]
          })
        : await systemApi.selectDirectory({ title: "选择包含 SKILL.md 的目录" })
    if (path && !disposed) imported = await assistantApi.importSkill(path)
  } catch (failure) {
    if (!disposed) error.value = failure.message || String(failure)
  } finally {
    saving.value = false
  }
  if (imported && !disposed)
    await savePatch({ skills: [...existing, imported] })
}

// 目录位置由后台按 Skill 标识解析。
async function openSkillFolder(skill) {
  try {
    const { path } = await assistantApi.skillFolder(skill.id)
    if (!disposed) await systemApi.openPath({ path })
  } catch (failure) {
    if (!disposed) error.value = failure.message || String(failure)
  }
}
onMounted(async () => {
  loading.value = true
  try {
    const result = await assistantApi.catalog()
    if (!disposed) catalog.value = result
  } catch (failure) {
    if (!disposed) error.value = failure.message || String(failure)
  } finally {
    loading.value = false
  }
})
onBeforeUnmount(() => {
  disposed = true
})
</script>
<style scoped lang="less">
.assistant-capabilities {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  color: var(--color-text);
  font-size: var(--font-size-sm);
  .assistant-capability-tabs {
    display: flex;
    flex: none;
    gap: 4px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--color-line);
    .assistant-capability-tab {
      flex: 1;
      padding: 8px;
      border: 0;
      border-radius: 6px;
      background: transparent;
      color: var(--color-text-muted);
      font: inherit;
      cursor: pointer;
      &.assistant-capability-active {
        background: var(--color-primary-soft);
        color: var(--color-primary);
      }
    }
  }
  .assistant-capability-content {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 16px;
    .assistant-capability-hint {
      margin: 0;
      color: var(--color-text-muted);
      font-size: var(--font-size-xs);
      line-height: 1.7;
    }
    .assistant-capability-error {
      margin: 0 0 12px;
      color: var(--color-danger);
    }
    .assistant-capability-actions {
      display: flex;
      gap: 8px;
      margin: 12px 0;
      .assistant-skill-file {
        display: none;
      }
    }
    .assistant-capability-button,
    .assistant-capability-icon {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      flex: none;
      gap: 6px;
      min-height: 32px;
      padding: 6px 10px;
      border: 1px solid var(--color-line);
      border-radius: 6px;
      background: var(--color-panel);
      color: var(--color-text);
      font: inherit;
      cursor: pointer;
      &:hover {
        background: var(--color-panel-soft);
      }
      &:disabled {
        opacity: 0.45;
        cursor: default;
      }
    }
    .assistant-capability-icon {
      width: 28px;
      min-height: 28px;
      padding: 0;
      border-color: transparent;
      color: var(--color-text-muted);
    }
    .assistant-capability-row {
      display: flex;
      align-items: center;
      gap: 8px;
      padding: 14px 0;
      border-bottom: 1px solid var(--color-line);
      .assistant-capability-info {
        display: flex;
        flex: 1;
        min-width: 0;
        flex-direction: column;
        gap: 4px;
        .assistant-capability-name {
          font-size: var(--font-size-sm);
          overflow-wrap: anywhere;
        }
        .assistant-capability-id {
          color: var(--color-text-soft);
          font-size: var(--font-size-xs);
        }
      }
    }
    .assistant-tool-module {
      margin-top: 18px;
      .assistant-tool-module-title {
        margin: 0;
        font-size: var(--font-size-base);
      }
    }
    .assistant-skill-editor {
      margin: 12px 0;
      padding: 12px;
      border: 1px solid var(--color-line);
      border-radius: 8px;
      background: var(--color-panel-soft);
      .assistant-skill-field {
        display: flex;
        flex-direction: column;
        gap: 6px;
        margin-bottom: 10px;
        :deep(input),
        :deep(textarea) {
          width: 100%;
          padding: 8px;
          border: 1px solid var(--color-line);
          border-radius: 6px;
          background: var(--color-panel);
          color: var(--color-text);
          font: inherit;
          line-height: 1.6;
        }
      }
    }
  }
}
</style>
