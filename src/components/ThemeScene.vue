<template>
  <!-- 空状态插画 -->
  <div v-if="mode === 'empty'" class="theme-empty-scene">
    <svg
      v-if="theme === 'starry-neko'"
      class="theme-scene-svg"
      viewBox="0 0 148 86"
      width="148"
      height="86"
      fill="none"
      aria-hidden="true"
    >
      <rect x="20" y="10" width="108" height="62" rx="10" fill="#1b2133" stroke="#323c58" stroke-width="1.8" />
      <path d="M98 18a10 10 0 1 0 6 18 8 8 0 1 1-6-18Z" fill="#f2c572" />
      <circle cx="44" cy="24" r="1.8" fill="#f2c572" />
      <circle cx="66" cy="19" r="1.4" fill="#a892e6" />
      <circle cx="114" cy="30" r="1.5" fill="#f2c572" />
      <path d="M52 72c0-14 6-22 16-22s16 8 16 22H52Z" fill="#2c334d" stroke="#f2c572" stroke-width="1.8" />
      <path d="M56 54l-2-9 8 4.5M80 54l2-9-8 4.5" fill="#2c334d" stroke="#f2c572" stroke-width="1.8" stroke-linejoin="round" />
      <circle cx="62" cy="60" r="1.8" fill="#f2c572" />
      <circle cx="74" cy="60" r="1.8" fill="#f2c572" />
    </svg>

    <svg
      v-else-if="theme === 'pixel-quest'"
      class="theme-scene-svg"
      viewBox="0 0 148 86"
      width="148"
      height="86"
      fill="none"
      aria-hidden="true"
    >
      <rect x="22" y="68" width="104" height="6" fill="#272a47" />
      <rect x="34" y="42" width="34" height="26" fill="#c98542" stroke="#141526" stroke-width="2" />
      <rect x="34" y="50" width="34" height="4" fill="#ffd166" />
      <rect x="47" y="48" width="8" height="10" fill="#ffd166" stroke="#141526" stroke-width="2" />
      <rect x="86" y="42" width="20" height="4" fill="#3be0c2" />
      <rect x="82" y="46" width="28" height="18" fill="#3be0c2" />
      <rect x="86" y="64" width="20" height="4" fill="#28bfa3" />
      <rect x="88" y="50" width="4" height="5" fill="#141526" />
      <rect x="100" y="50" width="4" height="5" fill="#141526" />
      <rect x="94" y="24" width="4" height="4" fill="#ffd166" />
      <rect x="90" y="28" width="12" height="4" fill="#ffd166" />
      <rect x="94" y="32" width="4" height="4" fill="#ffd166" />
    </svg>

    <svg
      v-else-if="theme === 'ink-wash'"
      class="theme-scene-svg"
      viewBox="0 0 148 86"
      width="148"
      height="86"
      fill="none"
      aria-hidden="true"
    >
      <path d="M18 62 48 26l26 26 22-18 34 28H18Z" fill="#649596" opacity="0.28" />
      <path d="M36 62 66 32l28 30H36Z" fill="#3d6e70" opacity="0.45" />
      <circle cx="108" cy="24" r="6" fill="#b84a3e" opacity="0.85" />
      <path d="M24 68c16-4 32 4 48 0s32-4 52 0" stroke="#8bb0b0" stroke-width="1.6" stroke-linecap="round" />
      <path d="M58 63h24l-4 4H62l-4-4Z" fill="#282c2f" />
    </svg>

    <svg
      v-else
      class="theme-scene-svg"
      viewBox="0 0 148 86"
      width="148"
      height="86"
      fill="none"
      aria-hidden="true"
    >
      <ellipse cx="74" cy="70" rx="48" ry="7" fill="#e6efe6" />
      <path d="M62 52h14v14a4 4 0 0 1-4 4h-6a4 4 0 0 1-4-4V52Z" fill="#faf4e8" stroke="#2d3b33" stroke-width="1.8" />
      <path d="M50 53c0-11 8-18 19-18s19 7 19 18H50Z" fill="#c97d6d" stroke="#2d3b33" stroke-width="1.8" />
      <circle cx="62" cy="44" r="2.6" fill="#fafdfa" />
      <circle cx="75" cy="42" r="3" fill="#fafdfa" />
      <path d="M104 68V48" stroke="#498662" stroke-width="2.4" stroke-linecap="round" />
      <path d="M104 50c-1-7-8-9-11-6-1 4 3 9 11 8M104 49c1-7 8-9 11-6 1 4-3 9-11 8" fill="#7da868" stroke="#2d3b33" stroke-width="1.6" />
    </svg>

    <span v-if="caption" class="theme-empty-caption">{{ caption }}</span>
  </div>

  <!-- 公告弹窗右上角头图 -->
  <svg
    v-else-if="theme === 'starry-neko'"
    class="theme-scene-svg"
    viewBox="0 0 156 104"
    width="146"
    height="96"
    fill="none"
    aria-hidden="true"
  >
    <circle cx="96" cy="54" r="38" fill="#a892e6" opacity="0.22" />
    <path d="M108 18a14 14 0 1 0 9 25 11 11 0 1 1-9-25Z" fill="#f2c572" />
    <circle cx="48" cy="28" r="2" fill="#f2c572" />
    <circle cx="74" cy="22" r="1.6" fill="#a892e6" />
    <path d="M46 88c0-18 8-28 22-28s22 10 22 28H46Z" fill="#2c334d" stroke="#f2c572" stroke-width="2" />
    <path d="M52 64l-3-12 11 6M84 64l3-12-11 6" fill="#2c334d" stroke="#f2c572" stroke-width="2" stroke-linejoin="round" />
    <circle cx="60" cy="72" r="2.3" fill="#f2c572" />
    <circle cx="76" cy="72" r="2.3" fill="#f2c572" />
  </svg>

  <svg
    v-else-if="theme === 'pixel-quest'"
    class="theme-scene-svg"
    viewBox="0 0 156 104"
    width="146"
    height="96"
    fill="none"
    aria-hidden="true"
  >
    <rect x="46" y="34" width="64" height="50" fill="#272a47" stroke="#3be0c2" stroke-width="3" />
    <rect x="58" y="46" width="12" height="12" fill="#ffd166" />
    <rect x="76" y="46" width="22" height="6" fill="#3be0c2" />
    <rect x="76" y="58" width="16" height="6" fill="#ff6b8b" />
    <rect x="104" y="18" width="16" height="16" fill="#ffd166" />
    <rect x="110" y="22" width="4" height="8" fill="#141526" />
  </svg>

  <svg
    v-else-if="theme === 'ink-wash'"
    class="theme-scene-svg"
    viewBox="0 0 156 104"
    width="146"
    height="96"
    fill="none"
    aria-hidden="true"
  >
    <circle cx="106" cy="48" r="34" fill="#649596" opacity="0.16" />
    <path d="M24 88 64 36l34 40 20-24 22 36H24Z" fill="#3d6e70" opacity="0.4" />
    <rect x="102" y="22" width="22" height="22" rx="3" fill="#b84a3e" />
    <rect x="105" y="25" width="16" height="16" rx="1.5" stroke="#fcfaf5" stroke-width="1.6" />
  </svg>

  <svg
    v-else
    class="theme-scene-svg"
    viewBox="0 0 156 104"
    width="146"
    height="96"
    fill="none"
    aria-hidden="true"
  >
    <circle cx="96" cy="54" r="38" fill="#a4d1b1" opacity="0.32" />
    <path d="M84 88V44" stroke="#498662" stroke-width="3.2" stroke-linecap="round" />
    <path d="M84 48c-2-14-16-20-23-14-3 9 5 20 23 18M84 44c2-14 16-20 23-14 3 9-5 20-23 18" fill="#7da868" stroke="#2d3b33" stroke-width="2" stroke-linejoin="round" />
    <circle cx="118" cy="64" r="8" fill="#a4d1b1" stroke="#498662" stroke-width="1.8" />
  </svg>
</template>

<script setup>
defineProps({
  theme: {
    type: String,
    default: "matcha-forest"
  },
  mode: {
    type: String,
    default: "empty"
  },
  caption: {
    type: String,
    default: ""
  }
})
</script>

<style scoped lang="less">
.theme-scene-svg {
  display: block;
  flex: none;
}

.theme-empty-scene {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  margin-bottom: 6px;

  .theme-empty-caption {
    color: var(--color-text-soft);
    font-size: var(--font-size-xs);
  }
}
</style>
