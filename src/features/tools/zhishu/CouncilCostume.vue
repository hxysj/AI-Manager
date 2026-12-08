<template>
  <span
    v-if="outfit"
    class="official-costume"
    :style="outfit.style"
    aria-hidden="true"
  >
    <span class="official-hat" />
    <span class="official-robe"
      ><span class="official-badge">{{ outfit.label }}</span></span
    >
  </span>
</template>

<script setup>
import { computed } from "vue"

const props = defineProps({ role: { type: String, required: true } })

// 官服只取本职标识，职责继承和模型变更不参与外观计算。
const costumes = {
  chair: ["中", "#70424f", "#e7bc85", "4px 4px 1px 1px"],
  critic: ["门", "#32575a", "#b2cdb7", "7px 7px 2px 2px"],
  planner: ["尚", "#46527c", "#b6c9e7", "3px 3px 2px 2px"],
  engineering: ["工", "#56656b", "#d1d6bb", "2px 2px 1px 1px"],
  product: ["礼", "#765d42", "#f3d3a4", "8px 8px 2px 2px"],
  resources: ["户", "#526449", "#ced79b", "5px 5px 2px 2px"],
  risk: ["兵", "#814743", "#efb6a1", "2px 2px 4px 4px"],
  compliance: ["刑", "#51516a", "#d4c0e1", "6px 6px 1px 1px"],
  organization: ["吏", "#376277", "#b4d9dc", "5px 5px 3px 3px"]
}

const outfit = computed(() => {
  const costume = costumes[props.role]
  if (!costume) return null
  const [label, robe, trim, hat] = costume
  return {
    label,
    style: {
      "--official-robe": robe,
      "--official-trim": trim,
      "--official-hat": hat
    }
  }
})
</script>

<style scoped lang="less">
.official-costume {
  display: inline-flex;
  width: 24px;
  height: 25px;
  flex: 0 0 24px;
  flex-direction: column;
  align-items: center;
  gap: 1px;

  .official-hat {
    width: 13px;
    height: 7px;
    border-radius: var(--official-hat);
    border-bottom: 2px solid var(--official-trim);
    background: var(--official-robe);
  }

  .official-robe {
    display: grid;
    width: 24px;
    height: 17px;
    place-items: center;
    clip-path: polygon(
      25% 0,
      75% 0,
      100% 44%,
      85% 80%,
      76% 66%,
      76% 100%,
      24% 100%,
      24% 66%,
      15% 80%,
      0 44%
    );
    background: var(--official-robe);

    .official-badge {
      display: grid;
      width: 11px;
      height: 11px;
      place-items: center;
      background: var(--official-trim);
      color: #242321;
      font-size: 8px;
      line-height: 1;
    }
  }
}
</style>
