<template>
  <!-- 1. 趴边探头：露出上半身与搭在边框上的两只小圆爪 -->
  <svg
    v-if="scene === 'peek'"
    class="sumikko-scene sumikko-scene-peek"
    viewBox="0 0 64 34"
    :width="width || 56"
    :height="height || 30"
    fill="none"
    aria-hidden="true"
  >
    <g v-if="character === 'shirokuma'">
      <circle
        cx="20"
        cy="10"
        r="5"
        fill="#fffdf7"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle
        cx="44"
        cy="10"
        r="5"
        fill="#fffdf7"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle cx="20" cy="10" r="2.2" fill="#f7d3d7" />
      <circle cx="44" cy="10" r="2.2" fill="#f7d3d7" />
      <path
        d="M13 32c0-13 6.5-21 19-21s19 8 19 21H13Z"
        fill="#fffdf7"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle cx="25.5" cy="21" r="1.7" fill="#4b3d33" />
      <circle cx="38.5" cy="21" r="1.7" fill="#4b3d33" />
      <ellipse cx="21.5" cy="24" rx="2.6" ry="1.3" fill="#f4bcc2" />
      <ellipse cx="42.5" cy="24" rx="2.6" ry="1.3" fill="#f4bcc2" />
      <ellipse cx="32" cy="23.4" rx="2.1" ry="1.3" fill="#5c4a3e" />
      <ellipse
        cx="18"
        cy="31"
        rx="4.2"
        ry="2.6"
        fill="#fffdf7"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
      <ellipse
        cx="46"
        cy="31"
        rx="4.2"
        ry="2.6"
        fill="#fffdf7"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
    </g>

    <g v-else-if="character === 'penguin'">
      <path
        d="M14 32c0-13 6.2-20.5 18-20.5S50 19 50 32H14Z"
        fill="#c9e2c3"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle cx="25.5" cy="21" r="1.7" fill="#4b3d33" />
      <circle cx="38.5" cy="21" r="1.7" fill="#4b3d33" />
      <ellipse
        cx="32"
        cy="24"
        rx="3.2"
        ry="1.9"
        fill="#eab94f"
        stroke="#5c4a3e"
        stroke-width="1.4"
      />
      <ellipse
        cx="18.5"
        cy="31"
        rx="4.2"
        ry="2.5"
        fill="#c9e2c3"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
      <ellipse
        cx="45.5"
        cy="31"
        rx="4.2"
        ry="2.5"
        fill="#c9e2c3"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
    </g>

    <g v-else-if="character === 'neko'">
      <path
        d="M18 17 15.8 7.5 24.5 12.2M46 17l2.2-9.5-8.7 4.7"
        fill="#f5e1b6"
        stroke="#5c4a3e"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <path
        d="M14 32c0-13 6.2-20.5 18-20.5S50 19 50 32H14Z"
        fill="#f5e1b6"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <ellipse cx="43.5" cy="18" rx="3.8" ry="2.8" fill="#d9ab78" />
      <circle cx="25.5" cy="21.5" r="1.7" fill="#4b3d33" />
      <circle cx="38.5" cy="21.5" r="1.7" fill="#4b3d33" />
      <path
        d="M29.4 24.4q1.3 1.5 2.6 0q1.3 1.5 2.6 0"
        stroke="#5c4a3e"
        stroke-width="1.5"
        stroke-linecap="round"
      />
      <ellipse
        cx="18.5"
        cy="31"
        rx="4.2"
        ry="2.5"
        fill="#f5e1b6"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
      <ellipse
        cx="45.5"
        cy="31"
        rx="4.2"
        ry="2.5"
        fill="#f5e1b6"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
    </g>

    <g v-else-if="character === 'tokage'">
      <path
        d="M46.5 16c2.6-.7 4.4.9 3.5 3.1M48.5 22.5c2.6-.3 4.1 1.4 3 3.4"
        fill="#98c9d7"
        stroke="#5c4a3e"
        stroke-width="1.7"
        stroke-linecap="round"
      />
      <path
        d="M14 32c0-13 6.2-20.5 18-20.5S50 19 50 32H14Z"
        fill="#bfe0e8"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle cx="25.5" cy="21" r="1.7" fill="#4b3d33" />
      <circle cx="38.5" cy="21" r="1.7" fill="#4b3d33" />
      <ellipse cx="21.8" cy="23.8" rx="2.3" ry="1.2" fill="#f4bcc2" />
      <ellipse cx="42.2" cy="23.8" rx="2.3" ry="1.2" fill="#f4bcc2" />
      <path
        d="M29.6 24q2.4 1.8 4.8 0"
        stroke="#5c4a3e"
        stroke-width="1.6"
        stroke-linecap="round"
      />
      <ellipse
        cx="18.5"
        cy="31"
        rx="4.2"
        ry="2.5"
        fill="#bfe0e8"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
      <ellipse
        cx="45.5"
        cy="31"
        rx="4.2"
        ry="2.5"
        fill="#bfe0e8"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
    </g>

    <g v-else-if="character === 'tonkatsu'">
      <path
        d="M14 32c-.8-5 1.2-10 4.5-12.5 2.5-4.5 7.5-7.8 13.5-7.8s11 3.3 13.5 7.8c3.3 2.5 5.3 7.5 4.5 12.5H14Z"
        fill="#d8a264"
        stroke="#5c4a3e"
        stroke-width="2"
        stroke-linejoin="round"
      />
      <circle cx="25.5" cy="21" r="1.7" fill="#4b3d33" />
      <circle cx="38.5" cy="21" r="1.7" fill="#4b3d33" />
      <ellipse
        cx="32"
        cy="24.6"
        rx="3.5"
        ry="2.3"
        fill="#f3b6ba"
        stroke="#5c4a3e"
        stroke-width="1.5"
      />
      <circle cx="30.8" cy="24.6" r="0.7" fill="#5c4a3e" />
      <circle cx="33.2" cy="24.6" r="0.7" fill="#5c4a3e" />
      <ellipse
        cx="18.5"
        cy="31"
        rx="4.2"
        ry="2.5"
        fill="#d8a264"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
      <ellipse
        cx="45.5"
        cy="31"
        rx="4.2"
        ry="2.5"
        fill="#d8a264"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
    </g>

    <g v-else>
      <path
        d="M32 13c-3.4-5-9.5-6.8-11-4-1.3 2.4 1.8 6.8 7.6 7.4M32 13c3.4-5 9.5-6.8 11-4 1.3 2.4-1.8 6.8-7.6 7.4"
        fill="#e57d76"
        stroke="#5c4a3e"
        stroke-width="1.9"
        stroke-linejoin="round"
      />
      <path
        d="M17 32c0-10.8 5.6-17.5 15-17.5S47 21.2 47 32H17Z"
        fill="#e5ba6c"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle cx="26.5" cy="23.5" r="1.6" fill="#4b3d33" />
      <circle cx="37.5" cy="23.5" r="1.6" fill="#4b3d33" />
      <ellipse cx="23" cy="26" rx="2.1" ry="1.1" fill="#f4bcc2" />
      <ellipse cx="41" cy="26" rx="2.1" ry="1.1" fill="#f4bcc2" />
      <ellipse
        cx="20"
        cy="31"
        rx="3.8"
        ry="2.3"
        fill="#e5ba6c"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
      <ellipse
        cx="44"
        cy="31"
        rx="3.8"
        ry="2.3"
        fill="#e5ba6c"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
    </g>
  </svg>

  <!-- 2. 公告弹窗头图：角落生物叠叠乐绘本插画 -->
  <svg
    v-else-if="scene === 'stack'"
    class="sumikko-scene sumikko-scene-stack"
    viewBox="0 0 180 120"
    :width="width || 156"
    :height="height || 104"
    fill="none"
    aria-hidden="true"
  >
    <circle cx="96" cy="64" r="46" fill="#f4e0b9" opacity="0.38" />
    <circle cx="132" cy="40" r="28" fill="#bfe0e8" opacity="0.4" />
    <!-- 装饰小星与草叶 -->
    <path
      d="M32 34l2.2 4.5 4.8.7-3.5 3.4.8 4.8-4.3-2.3-4.3 2.3.8-4.8-3.5-3.4 4.8-.7L32 34Z"
      fill="#eab94f"
      opacity="0.7"
    />
    <circle cx="152" cy="76" r="3" fill="#f3b6ba" opacity="0.75" />
    <circle cx="44" cy="84" r="2.5" fill="#9bc98c" opacity="0.8" />
    <!-- 底层左：企鹅？ -->
    <g transform="translate(46, 56)">
      <path
        d="M4 34c0-13 6-21 16-21s16 8 16 21c0 8.5-5.8 13-16 13S4 42.5 4 34Z"
        fill="#c9e2c3"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <ellipse cx="20" cy="40" rx="9.5" ry="5.6" fill="#fffdf7" />
      <circle cx="14.5" cy="27" r="1.7" fill="#4b3d33" />
      <circle cx="25.5" cy="27" r="1.7" fill="#4b3d33" />
      <ellipse
        cx="20"
        cy="30"
        rx="3.2"
        ry="1.9"
        fill="#eab94f"
        stroke="#5c4a3e"
        stroke-width="1.4"
      />
    </g>
    <!-- 底层右：蜥蜴 -->
    <g transform="translate(88, 56)">
      <path
        d="M4 34c0-13 6-21 16-21s16 8 16 21c0 8.5-5.8 13-16 13S4 42.5 4 34Z"
        fill="#bfe0e8"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <ellipse cx="20" cy="40" rx="9.5" ry="5.6" fill="#fffdf7" />
      <circle cx="14.5" cy="27" r="1.7" fill="#4b3d33" />
      <circle cx="25.5" cy="27" r="1.7" fill="#4b3d33" />
      <ellipse cx="11" cy="30" rx="2.3" ry="1.2" fill="#f4bcc2" />
      <ellipse cx="29" cy="30" rx="2.3" ry="1.2" fill="#f4bcc2" />
      <path
        d="M17.5 30q2.5 1.8 5 0"
        stroke="#5c4a3e"
        stroke-width="1.6"
        stroke-linecap="round"
      />
    </g>
    <!-- 顶层中：白熊叠叠乐 -->
    <g transform="translate(67, 18)">
      <circle
        cx="11"
        cy="11"
        r="4.6"
        fill="#fffdf7"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle
        cx="29"
        cy="11"
        r="4.6"
        fill="#fffdf7"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle cx="11" cy="11" r="2" fill="#f7d3d7" />
      <circle cx="29" cy="11" r="2" fill="#f7d3d7" />
      <path
        d="M4 31c0-12 6-19 16-19s16 7 16 19c0 8-5.8 12.5-16 12.5S4 39 4 31Z"
        fill="#fffdf7"
        stroke="#5c4a3e"
        stroke-width="2"
      />
      <circle cx="14.5" cy="24.5" r="1.7" fill="#4b3d33" />
      <circle cx="25.5" cy="24.5" r="1.7" fill="#4b3d33" />
      <ellipse cx="11" cy="27.5" rx="2.4" ry="1.3" fill="#f4bcc2" />
      <ellipse cx="29" cy="27.5" rx="2.4" ry="1.3" fill="#f4bcc2" />
      <ellipse cx="20" cy="27" rx="2" ry="1.2" fill="#5c4a3e" />
      <path
        d="M10.5 36c3.5 2.4 15.5 2.4 19 0"
        stroke="#e89da8"
        stroke-width="3.2"
        stroke-linecap="round"
      />
    </g>
    <!-- 角落小粉圆 -->
    <circle
      cx="134"
      cy="94"
      r="8"
      fill="#f6cbd2"
      stroke="#5c4a3e"
      stroke-width="1.8"
    />
    <circle cx="131.6" cy="93.2" r="1.1" fill="#4b3d33" />
    <circle cx="136.4" cy="93.2" r="1.1" fill="#4b3d33" />
  </svg>

  <!-- 3. 空状态：躲在墙角里的小家伙们 -->
  <div v-else-if="scene === 'empty'" class="sumikko-empty-scene">
    <svg
      class="sumikko-scene sumikko-scene-empty"
      viewBox="0 0 148 86"
      width="148"
      height="86"
      fill="none"
      aria-hidden="true"
    >
      <!-- 墙角折线与地板 -->
      <path
        d="M18 14v56h112"
        stroke="#d3c2a7"
        stroke-width="2"
        stroke-linecap="round"
        stroke-linejoin="round"
        stroke-dasharray="4 4"
      />
      <ellipse cx="74" cy="72" rx="48" ry="6" fill="#f3ecdd" />

      <!-- 左侧白熊靠墙角 -->
      <g transform="translate(26, 22)">
        <circle
          cx="11"
          cy="11"
          r="4.5"
          fill="#fffdf7"
          stroke="#5c4a3e"
          stroke-width="1.9"
        />
        <circle
          cx="29"
          cy="11"
          r="4.5"
          fill="#fffdf7"
          stroke="#5c4a3e"
          stroke-width="1.9"
        />
        <circle cx="11" cy="11" r="2" fill="#f7d3d7" />
        <circle cx="29" cy="11" r="2" fill="#f7d3d7" />
        <path
          d="M4 33c0-12 6-19 16-19s16 7 16 19c0 8-5.8 12.5-16 12.5S4 41 4 33Z"
          fill="#fffdf7"
          stroke="#5c4a3e"
          stroke-width="1.9"
        />
        <circle cx="14.5" cy="26.5" r="1.6" fill="#4b3d33" />
        <circle cx="25.5" cy="26.5" r="1.6" fill="#4b3d33" />
        <ellipse cx="20" cy="29" rx="1.9" ry="1.2" fill="#5c4a3e" />
        <path
          d="M10.5 38c3.5 2.2 15.5 2.2 19 0"
          stroke="#e89da8"
          stroke-width="3"
          stroke-linecap="round"
        />
      </g>

      <!-- 中间主角随模块变化 -->
      <g v-if="character === 'neko'" transform="translate(64, 24)">
        <path
          d="M9 17 7 8l7.5 4.2M31 17l2-9-7.5 4.2"
          fill="#f5e1b6"
          stroke="#5c4a3e"
          stroke-width="1.9"
          stroke-linejoin="round"
        />
        <path
          d="M5 33c0-11.5 5.8-18.5 15-18.5s15 7 15 18.5c0 7.8-5.5 12-15 12S5 40.8 5 33Z"
          fill="#f5e1b6"
          stroke="#5c4a3e"
          stroke-width="1.9"
        />
        <circle cx="15" cy="27.5" r="1.6" fill="#4b3d33" />
        <circle cx="25" cy="27.5" r="1.6" fill="#4b3d33" />
        <path
          d="M17.8 30.2q1.1 1.2 2.2 0q1.1 1.2 2.2 0"
          stroke="#5c4a3e"
          stroke-width="1.5"
          stroke-linecap="round"
        />
      </g>
      <g v-else-if="character === 'tonkatsu'" transform="translate(64, 24)">
        <path
          d="M6 25c-.8-4 1.5-7.6 5-8.6 2.4-2.8 5.8-3.8 9-3.4 3.2-.4 6.6.6 9 3.4 3.5 1 5.8 4.6 5 8.6 2 3 2 7 .2 10.2.6 4-1.8 7.8-5.8 8.6-2.7 2-5.8 2.4-8.4 2.2-2.6.2-5.7-.2-8.4-2.2-4-.8-6.4-4.6-5.8-8.6-1.8-3.2-1.8-7.2.2-10.2Z"
          fill="#d8a264"
          stroke="#5c4a3e"
          stroke-width="1.9"
          stroke-linejoin="round"
        />
        <circle cx="15" cy="27.5" r="1.6" fill="#4b3d33" />
        <circle cx="25" cy="27.5" r="1.6" fill="#4b3d33" />
        <ellipse
          cx="20"
          cy="31"
          rx="3.4"
          ry="2.2"
          fill="#f3b6ba"
          stroke="#5c4a3e"
          stroke-width="1.4"
        />
      </g>
      <g v-else-if="character === 'nisetsumuri'" transform="translate(62, 26)">
        <circle
          cx="24"
          cy="22"
          r="11.5"
          fill="#d9cfe6"
          stroke="#5c4a3e"
          stroke-width="1.9"
        />
        <path
          d="M24 16.5a5.5 5.5 0 1 1-5 7.8 3.2 3.2 0 1 1 5.8-2.8"
          stroke="#7f6f96"
          stroke-width="1.8"
          stroke-linecap="round"
        />
        <path
          d="M6 34.5c0-5 3.8-8.2 9.4-8.2h12.2c3.5 0 6 2.5 6 5.6 0 3.6-3.2 6-8.4 6H12.2c-3.8 0-6.2-1.2-6.2-3.4Z"
          fill="#f6efe2"
          stroke="#5c4a3e"
          stroke-width="1.9"
        />
        <path
          d="M9.5 28 7.5 22.5M13.5 27.2 12.8 22"
          stroke="#5c4a3e"
          stroke-width="1.7"
          stroke-linecap="round"
        />
        <circle cx="11.5" cy="32.2" r="1.3" fill="#4b3d33" />
      </g>
      <g v-else transform="translate(64, 24)">
        <path
          d="M5 33c0-11.5 5.8-18.5 15-18.5s15 7 15 18.5c0 7.8-5.5 12-15 12S5 40.8 5 33Z"
          fill="#c9e2c3"
          stroke="#5c4a3e"
          stroke-width="1.9"
        />
        <ellipse cx="20" cy="38.5" rx="8.8" ry="5.2" fill="#fffdf7" />
        <circle cx="15" cy="27" r="1.6" fill="#4b3d33" />
        <circle cx="25" cy="27" r="1.6" fill="#4b3d33" />
        <ellipse
          cx="20"
          cy="30"
          rx="3"
          ry="1.8"
          fill="#eab94f"
          stroke="#5c4a3e"
          stroke-width="1.4"
        />
      </g>

      <!-- 右侧小粉圆 & 杂草 -->
      <circle
        cx="112"
        cy="59"
        r="8.5"
        fill="#c6e3ec"
        stroke="#5c4a3e"
        stroke-width="1.8"
      />
      <circle cx="109.5" cy="58.2" r="1.1" fill="#4b3d33" />
      <circle cx="114.5" cy="58.2" r="1.1" fill="#4b3d33" />
      <path
        d="M124 64c-1-4-4.5-6.5-6.8-5.4-2 1-1 5.6 3.8 7.6M124 64c1-4 4.5-6.5 6.8-5.4 2 1 1 5.6-3.8 7.6"
        fill="#a8d59b"
        stroke="#5c4a3e"
        stroke-width="1.6"
        stroke-linejoin="round"
      />
    </svg>
    <span v-if="caption" class="sumikko-empty-caption">{{ caption }}</span>
  </div>

  <!-- 4. 页面右下角淡彩叠叠乐水印（低透明不遮挡交互） -->
  <svg
    v-else
    class="sumikko-scene sumikko-scene-backdrop"
    viewBox="0 0 220 140"
    width="220"
    height="140"
    fill="none"
    aria-hidden="true"
  >
    <circle cx="156" cy="96" r="56" fill="#f4e0b9" opacity="0.32" />
    <circle cx="96" cy="108" r="42" fill="#bfe0e8" opacity="0.28" />
    <!-- 角落大团子：根据当前视图切换主色 -->
    <g transform="translate(96, 36)">
      <path
        v-if="character === 'neko'"
        d="M19 25 14 7 32 16M75 25 80 7 62 16"
        :fill="backdropTone"
        stroke="#7f6d5f"
        stroke-width="2.2"
        stroke-linejoin="round"
      />
      <template v-else-if="character === 'shirokuma'">
        <circle
          cx="23"
          cy="18"
          r="9.5"
          :fill="backdropTone"
          stroke="#7f6d5f"
          stroke-width="2.2"
        />
        <circle
          cx="71"
          cy="18"
          r="9.5"
          :fill="backdropTone"
          stroke="#7f6d5f"
          stroke-width="2.2"
        />
      </template>
      <path
        d="M8 66c0-27 14-44 39-44s39 17 39 44c0 19-14 30-39 30S8 85 8 66Z"
        :fill="backdropTone"
        stroke="#7f6d5f"
        stroke-width="2.2"
      />
      <ellipse
        v-if="character === 'penguin' || character === 'tokage'"
        cx="47"
        cy="78"
        rx="22"
        ry="13"
        fill="#fffdf7"
        opacity="0.7"
      />
      <circle cx="34" cy="52" r="3.2" fill="#7f6d5f" />
      <circle cx="60" cy="52" r="3.2" fill="#7f6d5f" />
      <ellipse cx="26" cy="59" rx="5.5" ry="2.8" fill="#f4bcc2" opacity="0.8" />
      <ellipse cx="68" cy="59" rx="5.5" ry="2.8" fill="#f4bcc2" opacity="0.8" />
      <ellipse
        v-if="character === 'penguin'"
        cx="47"
        cy="58"
        rx="6.5"
        ry="3.8"
        fill="#eab94f"
        stroke="#7f6d5f"
        stroke-width="1.8"
      />
      <ellipse
        v-else-if="character === 'tonkatsu'"
        cx="47"
        cy="59"
        rx="7"
        ry="4.6"
        fill="#f3b6ba"
        stroke="#7f6d5f"
        stroke-width="1.8"
      />
      <path
        v-else
        d="M42 58q5 4 10 0"
        stroke="#7f6d5f"
        stroke-width="2.2"
        stroke-linecap="round"
      />
    </g>
    <!-- 旁边挤着的两颗小小粉圆 -->
    <g transform="translate(52, 86)">
      <circle
        cx="18"
        cy="24"
        r="15"
        fill="#f6cbd2"
        stroke="#7f6d5f"
        stroke-width="2"
      />
      <circle cx="13.5" cy="22.5" r="1.8" fill="#7f6d5f" />
      <circle cx="22.5" cy="22.5" r="1.8" fill="#7f6d5f" />
      <circle
        cx="42"
        cy="28"
        r="13"
        fill="#f7e4b2"
        stroke="#7f6d5f"
        stroke-width="2"
      />
      <circle cx="38.2" cy="26.8" r="1.6" fill="#7f6d5f" />
      <circle cx="45.8" cy="26.8" r="1.6" fill="#7f6d5f" />
    </g>
    <!-- 角落小茶杯/小草点缀 -->
    <path
      d="M188 112c-2-8-9-13-13.5-11-4 2-2 11 7.5 15M188 112c2-8 9-13 13.5-11 4 2 2 11-7.5 15"
      fill="#a8d59b"
      stroke="#7f6d5f"
      stroke-width="1.8"
      stroke-linejoin="round"
    />
  </svg>
</template>

<script setup>
import { computed } from "vue"

const props = defineProps({
  scene: {
    type: String,
    default: "peek"
  },
  character: {
    type: String,
    default: "shirokuma"
  },
  caption: {
    type: String,
    default: ""
  },
  width: {
    type: [Number, String],
    default: 0
  },
  height: {
    type: [Number, String],
    default: 0
  }
})

const backdropToneMap = {
  shirokuma: "#fffdf7",
  penguin: "#c9e2c3",
  tonkatsu: "#d8a264",
  neko: "#f5e1b6",
  tokage: "#bfe0e8",
  ebifurai: "#e5ba6c",
  tapioca: "#f6cbd2",
  zassou: "#b8dfaa",
  nisetsumuri: "#d9cfe6"
}

const backdropTone = computed(
  () => backdropToneMap[props.character] || "#fffdf7"
)
</script>

<style scoped lang="less">
.sumikko-scene {
  display: block;
  flex: none;
}

.sumikko-empty-scene {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  margin-bottom: 6px;

  .sumikko-empty-caption {
    color: var(--color-text-soft);
    font-size: var(--font-size-xs);
  }
}

.sumikko-scene-backdrop {
  opacity: 0.26;
  mix-blend-mode: multiply;
}
</style>
