<template>
  <svg
    class="theme-sprite"
    viewBox="0 0 48 48"
    :width="size"
    :height="size"
    fill="none"
    aria-hidden="true"
  >
    <!-- ========== 星夜猫咖 ========== -->
    <g v-if="name === 'black-cat'">
      <path
        d="M13 20 11 9l8.5 5M35 20l2-11-8.5 5"
        fill="#2c334d"
        stroke="#f2c572"
        stroke-width="1.8"
        stroke-linejoin="round"
      />
      <path
        d="M10 30c0-10 5.5-16.5 14-16.5S38 20 38 30c0 7.4-5.2 11.5-14 11.5S10 37.4 10 30Z"
        fill="#2c334d"
        stroke="#f2c572"
        stroke-width="1.8"
      />
      <circle cx="18.8" cy="25.5" r="2.2" fill="#f2c572" />
      <circle cx="29.2" cy="25.5" r="2.2" fill="#f2c572" />
      <circle cx="18.8" cy="25.5" r="0.9" fill="#131724" />
      <circle cx="29.2" cy="25.5" r="0.9" fill="#131724" />
      <path
        d="M22 29.2q2 1.8 4 0"
        stroke="#f2c572"
        stroke-width="1.5"
        stroke-linecap="round"
      />
      <path
        d="M14.5 36.2c3.2 2 15.8 2 19 0"
        stroke="#a892e6"
        stroke-width="2.6"
        stroke-linecap="round"
      />
      <circle cx="24" cy="37.8" r="2.2" fill="#f2c572" />
    </g>
    <g v-else-if="name === 'orange-cat'">
      <path
        d="M13 20 11 9l8.5 5M35 20l2-11-8.5 5"
        fill="#e8ab68"
        stroke="#45332a"
        stroke-width="1.8"
        stroke-linejoin="round"
      />
      <path
        d="M10 30c0-10 5.5-16.5 14-16.5S38 20 38 30c0 7.4-5.2 11.5-14 11.5S10 37.4 10 30Z"
        fill="#e8ab68"
        stroke="#45332a"
        stroke-width="1.8"
      />
      <path
        d="M21 15v4M24 14.5v5M27 15v4"
        stroke="#b97538"
        stroke-width="1.7"
        stroke-linecap="round"
      />
      <ellipse cx="24" cy="34.5" rx="8" ry="5" fill="#fff5e4" />
      <circle cx="18.8" cy="25.5" r="1.7" fill="#282124" />
      <circle cx="29.2" cy="25.5" r="1.7" fill="#282124" />
      <path
        d="M21.8 28.5q1.1 1.2 2.2 0q1.1 1.2 2.2 0"
        stroke="#45332a"
        stroke-width="1.5"
        stroke-linecap="round"
      />
    </g>
    <g v-else-if="name === 'ragdoll'">
      <path
        d="M13 20 11 9l8.5 5M35 20l2-11-8.5 5"
        fill="#8b7e99"
        stroke="#f4efe6"
        stroke-width="1.8"
        stroke-linejoin="round"
      />
      <path
        d="M10 30c0-10 5.5-16.5 14-16.5S38 20 38 30c0 7.4-5.2 11.5-14 11.5S10 37.4 10 30Z"
        fill="#f4efe6"
        stroke="#8b7e99"
        stroke-width="1.8"
      />
      <ellipse cx="24" cy="27" rx="9" ry="5.5" fill="#d9d1e3" />
      <circle cx="19" cy="26" r="2" fill="#6fa9e8" />
      <circle cx="29" cy="26" r="2" fill="#6fa9e8" />
      <path
        d="M22.2 29.2q1.8 1.4 3.6 0"
        stroke="#5d526b"
        stroke-width="1.5"
        stroke-linecap="round"
      />
    </g>
    <g v-else-if="name === 'calico'">
      <path
        d="M13 20 11 9l8.5 5M35 20l2-11-8.5 5"
        fill="#f5ede0"
        stroke="#574a44"
        stroke-width="1.8"
        stroke-linejoin="round"
      />
      <path
        d="M10 30c0-10 5.5-16.5 14-16.5S38 20 38 30c0 7.4-5.2 11.5-14 11.5S10 37.4 10 30Z"
        fill="#f5ede0"
        stroke="#574a44"
        stroke-width="1.8"
      />
      <ellipse cx="16.5" cy="19.5" rx="4.5" ry="3.2" fill="#e09a58" />
      <ellipse cx="32.5" cy="21" rx="4" ry="3" fill="#3a405a" />
      <circle cx="19" cy="26" r="1.6" fill="#2c2627" />
      <circle cx="29" cy="26" r="1.6" fill="#2c2627" />
      <path
        d="M22 28.8q2 1.5 4 0"
        stroke="#574a44"
        stroke-width="1.5"
        stroke-linecap="round"
      />
    </g>
    <g v-else-if="name === 'crescent'">
      <path
        d="M29.5 10.5a13.5 13.5 0 1 0 8 24.5 11 11 0 1 1-8-24.5Z"
        fill="#f2c572"
        stroke="#ffe5ad"
        stroke-width="1.6"
        stroke-linejoin="round"
      />
      <path
        d="M33 13l1.4 3 3.1.5-2.2 2.2.5 3.1-2.8-1.5-2.8 1.5.5-3.1-2.2-2.2 3.1-.5L33 13Z"
        fill="#a892e6"
      />
    </g>
    <g v-else-if="name === 'latte'">
      <path
        d="M12 20h20v12a9 9 0 0 1-9 9h-2a9 9 0 0 1-9-9V20Z"
        fill="#2b334d"
        stroke="#f2c572"
        stroke-width="1.8"
      />
      <path
        d="M32 23h3.5a3.5 3.5 0 0 1 0 7H32"
        stroke="#f2c572"
        stroke-width="1.8"
        stroke-linecap="round"
      />
      <path
        d="M18 15c0-2 1.8-2.5 1.8-4.5M24 15c0-2 1.8-2.5 1.8-4.5"
        stroke="#a892e6"
        stroke-width="1.8"
        stroke-linecap="round"
      />
      <circle cx="22" cy="30" r="3.2" fill="#f2c572" />
    </g>

    <!-- ========== 8-Bit 像素冒险 ========== -->
    <g v-else-if="name === 'slime'">
      <rect x="16" y="14" width="16" height="4" fill="#3be0c2" />
      <rect x="12" y="18" width="24" height="4" fill="#3be0c2" />
      <rect x="8" y="22" width="32" height="14" fill="#3be0c2" />
      <rect x="12" y="36" width="24" height="4" fill="#28bfa3" />
      <rect x="14" y="24" width="4" height="6" fill="#141526" />
      <rect x="30" y="24" width="4" height="6" fill="#141526" />
      <rect x="20" y="30" width="8" height="3" fill="#141526" />
      <rect x="12" y="20" width="4" height="4" fill="#b4fff0" />
    </g>
    <g v-else-if="name === 'heart'">
      <rect x="12" y="12" width="8" height="4" fill="#ff6b8b" />
      <rect x="28" y="12" width="8" height="4" fill="#ff6b8b" />
      <rect x="8" y="16" width="32" height="10" fill="#ff6b8b" />
      <rect x="12" y="26" width="24" height="4" fill="#ff6b8b" />
      <rect x="16" y="30" width="16" height="4" fill="#e04c6e" />
      <rect x="20" y="34" width="8" height="4" fill="#e04c6e" />
      <rect x="12" y="16" width="4" height="4" fill="#ffd0db" />
    </g>
    <g v-else-if="name === 'chest'">
      <rect
        x="8"
        y="14"
        width="32"
        height="24"
        fill="#c98542"
        stroke="#141526"
        stroke-width="2"
      />
      <rect x="8" y="22" width="32" height="4" fill="#ffd166" />
      <rect
        x="20"
        y="20"
        width="8"
        height="10"
        fill="#ffd166"
        stroke="#141526"
        stroke-width="2"
      />
      <rect x="12" y="16" width="24" height="3" fill="#e6a65c" />
    </g>
    <g v-else-if="name === 'potion'">
      <rect x="19" y="8" width="10" height="4" fill="#ffd166" />
      <rect x="20" y="12" width="8" height="6" fill="#c7d0f5" />
      <rect x="14" y="18" width="20" height="4" fill="#ff6b8b" />
      <rect x="10" y="22" width="28" height="14" fill="#ff6b8b" />
      <rect x="14" y="36" width="20" height="4" fill="#d9486b" />
      <rect x="14" y="24" width="4" height="6" fill="#ffd0db" />
    </g>
    <g v-else-if="name === 'sword'">
      <rect x="30" y="8" width="6" height="6" fill="#d6e4ff" />
      <rect x="26" y="12" width="6" height="6" fill="#d6e4ff" />
      <rect x="22" y="16" width="6" height="6" fill="#9fb9ff" />
      <rect x="18" y="20" width="6" height="6" fill="#9fb9ff" />
      <rect x="12" y="22" width="12" height="4" fill="#ffd166" />
      <rect x="18" y="26" width="4" height="10" fill="#ffd166" />
      <rect x="10" y="30" width="8" height="8" fill="#c98542" />
    </g>
    <g v-else-if="name === 'ghost'">
      <rect x="14" y="10" width="20" height="4" fill="#d8deff" />
      <rect x="10" y="14" width="28" height="20" fill="#d8deff" />
      <rect x="10" y="34" width="6" height="4" fill="#d8deff" />
      <rect x="21" y="34" width="6" height="4" fill="#d8deff" />
      <rect x="32" y="34" width="6" height="4" fill="#d8deff" />
      <rect x="16" y="20" width="4" height="5" fill="#141526" />
      <rect x="28" y="20" width="4" height="5" fill="#141526" />
    </g>
    <g v-else-if="name === 'coin'">
      <rect x="16" y="8" width="16" height="4" fill="#ffd166" />
      <rect x="12" y="12" width="24" height="24" fill="#ffd166" />
      <rect x="16" y="36" width="16" height="4" fill="#e0a938" />
      <rect x="21" y="16" width="6" height="16" fill="#fff0b8" />
    </g>
    <g v-else-if="name === 'hourglass'">
      <rect x="12" y="8" width="24" height="4" fill="#ffd166" />
      <rect x="14" y="12" width="20" height="6" fill="#7b8cff" />
      <rect x="18" y="18" width="12" height="4" fill="#3be0c2" />
      <rect x="21" y="22" width="6" height="4" fill="#ffd166" />
      <rect x="18" y="26" width="12" height="4" fill="#7b8cff" />
      <rect x="14" y="30" width="20" height="6" fill="#3be0c2" />
      <rect x="12" y="36" width="24" height="4" fill="#ffd166" />
    </g>

    <!-- ========== 松烟水墨 ========== -->
    <g v-else-if="name === 'seal'">
      <rect x="11" y="11" width="26" height="26" rx="4" fill="#b84a3e" />
      <rect
        x="14.5"
        y="14.5"
        width="19"
        height="19"
        rx="2"
        stroke="#fcfaf5"
        stroke-width="1.8"
      />
      <path
        d="M24 17v14M18 22h12M19 27h10"
        stroke="#fcfaf5"
        stroke-width="1.8"
        stroke-linecap="round"
      />
    </g>
    <g v-else-if="name === 'bamboo'">
      <path
        d="M23 40V10"
        stroke="#3d6e70"
        stroke-width="3.2"
        stroke-linecap="round"
      />
      <path
        d="M20 20h6M20 30h6"
        stroke="#282c2f"
        stroke-width="1.6"
        stroke-linecap="round"
      />
      <path d="M24 18c5-4 11-4 13-2-3 4-8 6-13 5" fill="#628c7d" />
      <path d="M22 25c-5-4-11-3-13-1 3 4 8 5 13 4" fill="#3d6e70" />
    </g>
    <g v-else-if="name === 'fan'">
      <path
        d="M10 28a18 18 0 0 1 28 0l-14 10-14-10Z"
        fill="#e6f0ef"
        stroke="#3d6e70"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <path
        d="M24 38V14M24 38l-8-18M24 38l8-18"
        stroke="#649596"
        stroke-width="1.4"
      />
      <circle cx="24" cy="38" r="2.2" fill="#b84a3e" />
    </g>
    <g v-else-if="name === 'cloud'">
      <path
        d="M12 31a6 6 0 0 1 1-11.8A9 9 0 0 1 30.5 18a6.5 6.5 0 0 1 5.5 13H12Z"
        fill="#e6f0ef"
        stroke="#3d6e70"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <path
        d="M16 35h16"
        stroke="#b38a58"
        stroke-width="1.8"
        stroke-linecap="round"
      />
    </g>
    <g v-else-if="name === 'mountain'">
      <path d="M6 36 19 16l9 12 6-8 8 16H6Z" fill="#649596" opacity="0.85" />
      <path d="M12 36 24 19l12 17H12Z" fill="#3d6e70" />
      <circle cx="35" cy="14" r="3.5" fill="#b84a3e" />
    </g>
    <g v-else-if="name === 'pine'">
      <path
        d="M24 39V28"
        stroke="#5d6466"
        stroke-width="2.6"
        stroke-linecap="round"
      />
      <path d="M24 10 13 22h22L24 10Z" fill="#3d6e70" />
      <path d="M24 18 11 30h26L24 18Z" fill="#628c7d" />
    </g>

    <!-- ========== 森系抹茶 ========== -->
    <g v-else-if="name === 'sprout'">
      <path
        d="M24 38V21"
        stroke="#498662"
        stroke-width="2.6"
        stroke-linecap="round"
      />
      <path
        d="M24 23c-1-8-9-11-13-8-2 5 3 11 13 10"
        fill="#7da868"
        stroke="#2d3b33"
        stroke-width="1.7"
        stroke-linejoin="round"
      />
      <path
        d="M24 21c1-8 9-11 13-8 2 5-3 11-13 10"
        fill="#a4d1b1"
        stroke="#2d3b33"
        stroke-width="1.7"
        stroke-linejoin="round"
      />
      <path
        d="M15 38h18"
        stroke="#a87b29"
        stroke-width="2"
        stroke-linecap="round"
      />
    </g>
    <g v-else-if="name === 'clover'">
      <circle
        cx="19"
        cy="18"
        r="6"
        fill="#7da868"
        stroke="#2d3b33"
        stroke-width="1.6"
      />
      <circle
        cx="29"
        cy="18"
        r="6"
        fill="#a4d1b1"
        stroke="#2d3b33"
        stroke-width="1.6"
      />
      <circle
        cx="19"
        cy="28"
        r="6"
        fill="#a4d1b1"
        stroke="#2d3b33"
        stroke-width="1.6"
      />
      <circle
        cx="29"
        cy="28"
        r="6"
        fill="#7da868"
        stroke="#2d3b33"
        stroke-width="1.6"
      />
      <path
        d="M24 28c0 5-2 9-5 11"
        stroke="#498662"
        stroke-width="2.2"
        stroke-linecap="round"
      />
    </g>
    <g v-else-if="name === 'mushroom'">
      <path
        d="M18 26h12v10a4 4 0 0 1-4 4h-4a4 4 0 0 1-4-4V26Z"
        fill="#faf4e8"
        stroke="#2d3b33"
        stroke-width="1.8"
      />
      <path
        d="M9 27c0-9.5 6.5-16 15-16s15 6.5 15 16H9Z"
        fill="#c97d6d"
        stroke="#2d3b33"
        stroke-width="1.8"
        stroke-linejoin="round"
      />
      <circle cx="18" cy="20" r="2.2" fill="#fafdfa" />
      <circle cx="28" cy="18" r="2.6" fill="#fafdfa" />
      <circle cx="32" cy="23" r="1.6" fill="#fafdfa" />
    </g>
    <g v-else-if="name === 'pinecone'">
      <ellipse
        cx="24"
        cy="26"
        rx="10"
        ry="13"
        fill="#a87b4c"
        stroke="#2d3b33"
        stroke-width="1.8"
      />
      <path
        d="M16 20l16 8M16 28l16 6M32 20l-16 8M32 28l-16 6"
        stroke="#6e4d2d"
        stroke-width="1.5"
        stroke-linecap="round"
      />
      <path
        d="M24 13V9"
        stroke="#498662"
        stroke-width="2.4"
        stroke-linecap="round"
      />
    </g>
    <g v-else-if="name === 'hedgehog'">
      <path
        d="M11 32c0-11 6-18 14.5-18S39 21 39 32H11Z"
        fill="#8f7054"
        stroke="#2d3b33"
        stroke-width="1.8"
      />
      <path
        d="M19 32c0-7 4-11.5 9.5-11.5S38 25 38 32H19Z"
        fill="#f3e7d3"
        stroke="#2d3b33"
        stroke-width="1.8"
      />
      <circle cx="29" cy="26.5" r="1.6" fill="#2d3b33" />
      <circle cx="38" cy="28.5" r="2" fill="#2d3b33" />
      <ellipse cx="26" cy="29" rx="2" ry="1.1" fill="#e8a7a7" />
    </g>
    <g v-else>
      <!-- dewdrop / matcha 默认嫩叶露珠 -->
      <path
        d="M24 10c7 9 11 14 11 20a11 11 0 0 1-22 0c0-6 4-11 11-20Z"
        fill="#a4d1b1"
        stroke="#498662"
        stroke-width="1.8"
      />
      <circle cx="20.5" cy="28" r="2.2" fill="#fafdfa" />
    </g>
  </svg>
</template>

<script setup>
defineProps({
  name: {
    type: String,
    default: "sprout"
  },
  size: {
    type: [Number, String],
    default: 24
  }
})
</script>

<style scoped lang="less">
.theme-sprite {
  display: block;
  flex: none;
}
</style>
