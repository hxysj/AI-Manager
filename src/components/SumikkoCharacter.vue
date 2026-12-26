<template>
  <svg
    class="sumikko-character"
    viewBox="0 0 48 48"
    :width="size"
    :height="size"
    fill="none"
    :aria-label="characterMeta.label"
    role="img"
  >
    <!-- 白熊：怕冷的小白熊与粉色小包袱 -->
    <g v-if="resolvedName === 'shirokuma'">
      <circle
        cx="15"
        cy="13"
        r="4.8"
        fill="#fffdf7"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle
        cx="33"
        cy="13"
        r="4.8"
        fill="#fffdf7"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle cx="15" cy="13" r="2.2" fill="#f7d3d7" />
      <circle cx="33" cy="13" r="2.2" fill="#f7d3d7" />
      <path
        d="M9.5 30.5c0-11 5.6-17.5 14.5-17.5s14.5 6.5 14.5 17.5c0 7.6-5.2 12-14.5 12s-14.5-4.4-14.5-12Z"
        fill="#fffdf7"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle cx="19" cy="25.2" r="1.6" fill="#4b3d33" />
      <circle cx="29" cy="25.2" r="1.6" fill="#4b3d33" />
      <ellipse cx="15.5" cy="28" rx="2.5" ry="1.4" fill="#f4bcc2" />
      <ellipse cx="32.5" cy="28" rx="2.5" ry="1.4" fill="#f4bcc2" />
      <ellipse cx="24" cy="27.4" rx="2" ry="1.3" fill="#5c4a3e" />
      <path
        d="M14.5 36.2c3.2 2.4 15.8 2.4 19 0"
        stroke="#e89da8"
        stroke-width="3.4"
        stroke-linecap="round"
      />
      <circle
        cx="32.5"
        cy="36.2"
        r="2.6"
        fill="#f2b2bc"
        stroke="#5c4a3e"
        stroke-width="1.5"
      />
    </g>

    <!-- 企鹅？：抹茶绿身体、小黄嘴与头顶小问号 -->
    <g v-else-if="resolvedName === 'penguin'">
      <path
        d="M23.5 9.8c0-1.5 1.1-2.5 2.5-2.5s2.4 1 2.4 2.2c0 1.4-1.5 1.8-1.9 2.7"
        stroke="#6f5a4c"
        stroke-width="1.7"
        stroke-linecap="round"
      />
      <circle cx="26.4" cy="14.2" r="0.9" fill="#6f5a4c" />
      <path
        d="M10 31.5c0-10.8 5.5-17.2 14-17.2s14 6.4 14 17.2c0 7.4-5.1 11.3-14 11.3s-14-3.9-14-11.3Z"
        fill="#c9e2c3"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <ellipse cx="24" cy="36.2" rx="8.6" ry="5.2" fill="#fffdf7" />
      <circle cx="19" cy="25.2" r="1.6" fill="#4b3d33" />
      <circle cx="29" cy="25.2" r="1.6" fill="#4b3d33" />
      <ellipse
        cx="24"
        cy="28"
        rx="3"
        ry="1.8"
        fill="#eab94f"
        stroke="#5c4a3e"
        stroke-width="1.4"
      />
      <ellipse
        cx="18.2"
        cy="42.2"
        rx="2.8"
        ry="1.5"
        fill="#eab94f"
        stroke="#5c4a3e"
        stroke-width="1.4"
      />
      <ellipse
        cx="29.8"
        cy="42.2"
        rx="2.8"
        ry="1.5"
        fill="#eab94f"
        stroke="#5c4a3e"
        stroke-width="1.4"
      />
    </g>

    <!-- 炸猪排：金棕酥脆炸衣与 1% 粉色瘦肉小猪鼻 -->
    <g v-else-if="resolvedName === 'tonkatsu'">
      <path
        d="M11 22c-.8-3.8 1.4-7.2 4.8-8.2 2.2-2.6 5.4-3.6 8.2-3.3 2.8-.3 6 .7 8.2 3.3 3.4 1 5.6 4.4 4.8 8.2 2 2.8 2 6.8.2 9.8.6 3.8-1.8 7.5-5.6 8.3-2.5 2-5.4 2.4-7.6 2.2-2.2.2-5.1-.2-7.6-2.2-3.8-.8-6.2-4.5-5.6-8.3-1.8-3-1.8-7 .2-9.8Z"
        fill="#d8a264"
        stroke="#5c4a3e"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <circle cx="16.5" cy="18.5" r="1.1" fill="#b87f44" />
      <circle cx="31.5" cy="19.5" r="1.1" fill="#b87f44" />
      <circle cx="15.2" cy="34.5" r="1.1" fill="#b87f44" />
      <circle cx="32.5" cy="33.5" r="1.1" fill="#b87f44" />
      <circle cx="19" cy="24.5" r="1.6" fill="#4b3d33" />
      <circle cx="29" cy="24.5" r="1.6" fill="#4b3d33" />
      <ellipse
        cx="24"
        cy="28.2"
        rx="3.5"
        ry="2.4"
        fill="#f3b6ba"
        stroke="#5c4a3e"
        stroke-width="1.5"
      />
      <circle cx="22.8" cy="28.2" r="0.7" fill="#5c4a3e" />
      <circle cx="25.2" cy="28.2" r="0.7" fill="#5c4a3e" />
    </g>

    <!-- 猫咪：淡鹅黄三花小猫、三角耳与胡须 -->
    <g v-else-if="resolvedName === 'neko'">
      <path
        d="M13.5 19.5 11.6 10.5l7.8 4.4M34.5 19.5l1.9-9-7.8 4.4"
        fill="#f5e1b6"
        stroke="#5c4a3e"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <path
        d="M10 31c0-10.6 5.5-17 14-17s14 6.4 14 17c0 7.6-5.2 11.6-14 11.6S10 38.6 10 31Z"
        fill="#f5e1b6"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <ellipse cx="32.8" cy="21" rx="3.4" ry="2.6" fill="#d9ab78" />
      <ellipse cx="14.2" cy="35.5" rx="3" ry="2.2" fill="#d9ab78" />
      <circle cx="19.2" cy="25.8" r="1.6" fill="#4b3d33" />
      <circle cx="28.8" cy="25.8" r="1.6" fill="#4b3d33" />
      <path
        d="M21.8 28.4q1.1 1.3 2.2 0q1.1 1.3 2.2 0"
        stroke="#5c4a3e"
        stroke-width="1.5"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M11.8 26.8h3.4M11.6 29.4h3.2M32.8 26.8h3.4M33.2 29.4h3.2"
        stroke="#9b7b56"
        stroke-width="1.4"
        stroke-linecap="round"
      />
    </g>

    <!-- 蜥蜴：淡天蓝小恐龙、白肚皮与侧背鳍 -->
    <g v-else-if="resolvedName === 'tokage'">
      <path
        d="M34.5 18.2c2.5-.8 4.4.8 3.6 3.1M36.5 24.4c2.6-.3 4.2 1.5 3.1 3.5M36 30.8c2.4.1 3.7 1.8 2.4 3.5"
        fill="#98c9d7"
        stroke="#5c4a3e"
        stroke-width="1.7"
        stroke-linecap="round"
        stroke-linejoin="round"
      />
      <path
        d="M10 31c0-10.8 5.5-17.2 14-17.2s14 6.4 14 17.2c0 7.5-5.2 11.6-14 11.6S10 38.5 10 31Z"
        fill="#bfe0e8"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <ellipse cx="24" cy="36.5" rx="8.8" ry="5.1" fill="#fffdf7" />
      <circle cx="19" cy="25" r="1.6" fill="#4b3d33" />
      <circle cx="29" cy="25" r="1.6" fill="#4b3d33" />
      <ellipse cx="15.8" cy="27.6" rx="2.2" ry="1.2" fill="#f4bcc2" />
      <ellipse cx="32.2" cy="27.6" rx="2.2" ry="1.2" fill="#f4bcc2" />
      <path
        d="M21.8 27.6q2.2 1.8 4.4 0"
        stroke="#5c4a3e"
        stroke-width="1.6"
        stroke-linecap="round"
      />
    </g>

    <!-- 炸虾尾：金黄酥脆炸衣与红红虾尾 -->
    <g v-else-if="resolvedName === 'ebifurai'">
      <path
        d="M24 16c-3-4.6-8.4-6.4-9.8-3.8-1.2 2.2 1.6 6.2 6.8 6.8M24 16c3-4.6 8.4-6.4 9.8-3.8 1.2 2.2-1.6 6.2-6.8 6.8"
        fill="#e57d76"
        stroke="#5c4a3e"
        stroke-width="1.9"
        stroke-linejoin="round"
      />
      <path
        d="M13 30c0-8.4 4.4-13.5 11-13.5s11 5.1 11 13.5c0 7.4-4.2 12-11 12s-11-4.6-11-12Z"
        fill="#e5ba6c"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle cx="18" cy="22" r="1" fill="#c49446" />
      <circle cx="30" cy="35" r="1" fill="#c49446" />
      <circle cx="20" cy="27.5" r="1.5" fill="#4b3d33" />
      <circle cx="28" cy="27.5" r="1.5" fill="#4b3d33" />
      <ellipse cx="17.2" cy="30" rx="2" ry="1.1" fill="#f4bcc2" />
      <ellipse cx="30.8" cy="30" rx="2" ry="1.1" fill="#f4bcc2" />
    </g>

    <!-- 粉圆（珍珠）：粉、黄、蓝三颗挤在一起的小团子 -->
    <g v-else-if="resolvedName === 'tapioca'">
      <circle
        cx="14.5"
        cy="31.5"
        r="8.2"
        fill="#f6cbd2"
        stroke="#5c4a3e"
        stroke-width="1.9"
      />
      <circle cx="12.2" cy="30.8" r="1.2" fill="#4b3d33" />
      <circle cx="16.8" cy="30.8" r="1.2" fill="#4b3d33" />
      <circle
        cx="33.5"
        cy="31.5"
        r="8.2"
        fill="#c6e3ec"
        stroke="#5c4a3e"
        stroke-width="1.9"
      />
      <circle cx="31.2" cy="30.8" r="1.2" fill="#4b3d33" />
      <circle cx="35.8" cy="30.8" r="1.2" fill="#4b3d33" />
      <circle
        cx="24"
        cy="22.5"
        r="8.8"
        fill="#f7e4b2"
        stroke="#5c4a3e"
        stroke-width="1.9"
      />
      <circle cx="21.4" cy="21.8" r="1.3" fill="#4b3d33" />
      <circle cx="26.6" cy="21.8" r="1.3" fill="#4b3d33" />
      <path
        d="M23 24h2"
        stroke="#5c4a3e"
        stroke-width="1.3"
        stroke-linecap="round"
      />
    </g>

    <!-- 杂草：梦想成为花束的元气小草 -->
    <g v-else-if="resolvedName === 'zassou'">
      <path
        d="M24 23c-1.5-6.5-7.6-11-11.2-9.2-3.4 1.7-1.6 9.5 6.4 13M24 23c1.5-6.5 7.6-11 11.2-9.2 3.4 1.7 1.6 9.5-6.4 13"
        fill="#a8d59b"
        stroke="#5c4a3e"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <path
        d="M24 20c-.8-5 1.8-9.2 4.2-9.5 1.8-.2 2.4 3.4-.6 9.5"
        fill="#b8dfaa"
        stroke="#5c4a3e"
        stroke-width="1.8"
        stroke-linejoin="round"
      />
      <ellipse
        cx="24"
        cy="32.5"
        rx="9.5"
        ry="8.5"
        fill="#9bc98c"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <path
        d="M19.2 31.2q1.2-1.4 2.4 0M26.4 31.2q1.2-1.4 2.4 0"
        stroke="#4b3d33"
        stroke-width="1.6"
        stroke-linecap="round"
      />
      <path
        d="M21.8 34.4q2.2 2 4.4 0"
        stroke="#4b3d33"
        stroke-width="1.6"
        stroke-linecap="round"
      />
    </g>

    <!-- 伪蜗牛：背着螺旋壳的小蛞蝓 -->
    <g v-else>
      <circle
        cx="27.5"
        cy="24.5"
        r="11"
        fill="#d9cfe6"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <path
        d="M27.5 19.2a5.3 5.3 0 1 1-4.8 7.5 3.1 3.1 0 1 1 5.5-2.7"
        stroke="#7f6f96"
        stroke-width="1.8"
        stroke-linecap="round"
      />
      <path
        d="M11 35.8c0-5 3.8-8.2 9.4-8.2h12.2c3.5 0 6 2.5 6 5.6 0 3.6-3.2 6-8.4 6H17.2c-3.8 0-6.2-1.2-6.2-3.4Z"
        fill="#f6efe2"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <path
        d="M14.2 29.2 12.2 23.6M18 28.4 17.4 23"
        stroke="#5c4a3e"
        stroke-width="1.8"
        stroke-linecap="round"
      />
      <circle cx="12.1" cy="23.2" r="1.4" fill="#5c4a3e" />
      <circle cx="17.4" cy="22.6" r="1.4" fill="#5c4a3e" />
      <circle cx="16.2" cy="33.5" r="1.3" fill="#4b3d33" />
    </g>
  </svg>
</template>

<script>
export const SUMIKKO_CHARACTERS = [
  { id: "shirokuma", label: "白熊", motto: "裹着小包袱喝热茶，角落最暖和" },
  { id: "penguin", label: "企鹅？", motto: "我到底是不是企鹅呢？先吃根黄瓜" },
  { id: "tonkatsu", label: "炸猪排", motto: "1% 瘦肉 99% 肥肉，梦想被吃掉" },
  { id: "neko", label: "猫咪", motto: "害羞地把角落让给你，悄悄磨爪子" },
  { id: "tokage", label: "蜥蜴", motto: "其实是小恐龙，嘘——先保密哦" },
  { id: "ebifurai", label: "炸虾尾", motto: "和炸猪排一起，等着被吃掉" },
  { id: "tapioca", label: "粉圆", motto: "挤在杯底角落里的 Q 弹小伙伴" },
  { id: "zassou", label: "杂草", motto: "元气满满！总有一天要成为花束" },
  { id: "nisetsumuri", label: "伪蜗牛", motto: "背着捡来的壳，慢慢陪你写代码" }
]

const characterMap = new Map(SUMIKKO_CHARACTERS.map((item) => [item.id, item]))
</script>

<script setup>
import { computed } from "vue"

const props = defineProps({
  name: {
    type: String,
    default: "shirokuma"
  },
  size: {
    type: [Number, String],
    default: 28
  }
})

const resolvedName = computed(() =>
  characterMap.has(props.name) ? props.name : "shirokuma"
)

const characterMeta = computed(
  () => characterMap.get(resolvedName.value) || SUMIKKO_CHARACTERS[0]
)
</script>

<style scoped lang="less">
.sumikko-character {
  display: block;
  flex: none;
}
</style>
