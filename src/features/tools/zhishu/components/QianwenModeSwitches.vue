<template>
  <div class="qianwen-mode-switches" role="group" aria-label="千问网页模式">
    <label class="qianwen-setting">
      <span>模型</span>
      <select
        class="workspace-btn small"
        :value="settings.model"
        :disabled="disabled"
        aria-label="千问模型"
        @change="change('model', $event.target.value)"
      >
        <option value="Qwen-快速">Qwen-快速</option>
        <option value="Qwen3.7-Max">Qwen3.7-Max</option>
      </select>
    </label>
    <div
      class="qianwen-setting qianwen-conversation"
      role="group"
      aria-label="对话模式"
    >
      <span>对话</span>
      <button
        type="button"
        class="workspace-btn small mode-toggle"
        role="radio"
        :aria-checked="settings.conversationMode === 'quick'"
        :disabled="disabled"
        @click="change('conversationMode', 'quick')"
      >
        快速
      </button>
      <button
        type="button"
        class="workspace-btn small mode-toggle"
        role="radio"
        :aria-checked="settings.conversationMode === 'qwen-go'"
        :disabled="disabled"
        @click="change('conversationMode', 'qwen-go')"
      >
        千问Go!
      </button>
    </div>
    <button
      type="button"
      class="workspace-btn small mode-toggle"
      role="switch"
      :aria-checked="settings.thinkingResearch"
      :disabled="disabled"
      title="发送时同步切换千问思考研究"
      @click="change('thinkingResearch', !settings.thinkingResearch)"
    >
      思考研究
    </button>
    <label class="qianwen-setting qianwen-tool">
      <span>工具模式</span>
      <select
        class="workspace-btn small"
        :value="settings.toolMode"
        :disabled="disabled"
        aria-label="千问工具模式"
        @change="change('toolMode', $event.target.value)"
      >
        <option value="none">默认</option>
        <option value="qwen-go-work">千问Go!工作</option>
        <option value="video">AI生视频</option>
        <option value="ppt">PPT创作</option>
        <option value="image">AI生图</option>
        <option value="code">代码</option>
        <option value="translate">翻译</option>
        <option value="writing">AI写作</option>
        <option value="meeting">录音纪要</option>
        <option value="gaokao">千问高考</option>
        <option value="audio-video">音视频速读</option>
      </select>
    </label>
  </div>
</template>

<script setup>
defineProps({
  settings: { type: Object, required: true },
  disabled: Boolean
})
const emit = defineEmits(["change"])

function change(key, value) {
  emit("change", { key, value })
}
</script>

<style scoped lang="less">
.qianwen-mode-switches {
  display: flex;
  flex: none;
  flex-wrap: nowrap;
  align-items: center;
  gap: 3px;
  width: max-content;
  white-space: nowrap;

  .qianwen-setting {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 3px;
    min-width: 0;
    color: var(--text-muted);
    font-size: 11px;
    white-space: nowrap;
  }

  select.workspace-btn {
    width: 96px;
    min-width: 0;
    max-width: 96px;
    height: var(--workspace-control-height);
    padding: 0 5px;
    color: var(--text);
    background: var(--surface);
    font-size: 11px;
  }

  .qianwen-tool select.workspace-btn {
    width: 88px;
    max-width: 88px;
  }

  .mode-toggle.workspace-btn.small {
    height: var(--workspace-control-height);
    justify-content: center;
    padding-inline: 5px;
    padding-block: 0;
    font-size: 11px;
    line-height: 1;

    &[aria-checked="true"] {
      border-color: var(--blue-border);
      background: var(--blue-soft);
      color: var(--blue);
    }

    &:disabled {
      cursor: not-allowed;
    }
  }
}
</style>
