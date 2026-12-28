import { execFileSync } from "node:child_process"
import fs from "node:fs"
import path from "node:path"

// 将 5 张原始素材图自动去白底、按透明像素投影谷底裁切为独立透明 PNG，
// 校准骨骼贴图真实宽高比，输出标准声明式 pet.json（schemaVersion: 2）。
const rootDir = process.cwd()
const petDir = path.join(rootDir, "src/assets/pets/monkey_thief")
const rawDir = path.join(petDir, "raw")
const legacyDir = path.join(rootDir, "src/assets/pets/monkey_animations")
const cleanLegacy = process.argv.includes("--clean-legacy")

const expectedInputs = [
  {
    key: "parts",
    file: "parts.png",
    mode: "components",
    outDir: "parts",
    rowGroups: [
      { names: ["head", "ribbon", "torso"], outDir: "parts" },
      { names: ["arm_l", "arm_r", "leg_l", "leg_r"], outDir: "parts" },
      { names: ["tail", "sack"], outDir: "parts" }
    ]
  },
  {
    key: "expressions",
    file: "expressions.png",
    mode: "expressions_and_props",
    rowGroups: [
      { names: ["laugh", "blink", "focus"], outDir: "expressions" },
      { names: ["dizzy", "shy", "sleepy"], outDir: "expressions" },
      {
        names: ["laptop", "banana", "coffee", "notebook", "phone", "dumbbell"],
        outDir: "props"
      }
    ]
  },
  {
    key: "poses1",
    file: "poses-1.png",
    mode: "grid",
    outDir: "poses",
    rowGroups: [
      {
        names: ["idle", "greeting", "steal", "work_laptop"],
        outDir: "poses"
      },
      { names: ["sleep", "think", "jump", "peek"], outDir: "poses" }
    ]
  },
  {
    key: "poses2",
    file: "poses-2.png",
    mode: "grid",
    outDir: "poses",
    rowGroups: [
      { names: ["walk", "run", "salute", "wake_up"], outDir: "poses" },
      {
        names: ["read_book", "use_phone", "work", "exercise"],
        outDir: "poses"
      }
    ]
  },
  {
    key: "poses3",
    file: "poses-3.png",
    mode: "grid",
    outDir: "poses",
    rowGroups: [
      {
        names: ["drag_hold", "dizzy", "eat_banana", "drink_coffee"],
        outDir: "poses"
      },
      {
        names: ["listen_music", "celebrate", "shy", "angry_pout"],
        outDir: "poses"
      }
    ]
  }
]

function ensureDir(dir) {
  fs.mkdirSync(dir, { recursive: true })
}

// 兼容 png/jpg/webp 扩展名，方便直接拖入下载后的素材文件。
function resolveRawFile(baseName) {
  const stem = baseName.replace(/\.[^.]+$/, "")
  for (const ext of [".png", ".webp", ".jpg", ".jpeg"]) {
    const candidate = path.join(rawDir, `${stem}${ext}`)
    if (fs.existsSync(candidate)) return candidate
  }
  return ""
}

// 纯 Node 读取 PNG IHDR 头中的真实宽高，零额外依赖。
function readPngSize(filePath) {
  if (!fs.existsSync(filePath)) return null
  const fd = fs.openSync(filePath, "r")
  try {
    const header = Buffer.alloc(24)
    const bytesRead = fs.readSync(fd, header, 0, 24, 0)
    if (bytesRead < 24) return null
    if (
      header.subarray(0, 8).toString("hex") !== "89504e470d0a1a0a" ||
      header.subarray(12, 16).toString("ascii") !== "IHDR"
    ) {
      return null
    }
    const width = header.readUInt32BE(16)
    const height = header.readUInt32BE(20)
    if (!width || !height) return null
    return { width, height }
  } finally {
    fs.closeSync(fd)
  }
}

// 依据实际裁切 PNG 宽高比等比适配原设计包围盒并保持中心不变，避免贴图拉伸变形。
function calibrateBones(bones, baseDir) {
  if (!Array.isArray(bones)) return []
  return bones.map((bone) => {
    let next = { ...bone }
    if (bone.src) {
      const size = readPngSize(path.join(baseDir, bone.src))
      if (size && bone.w > 0 && bone.h > 0) {
        const aspect = size.width / size.height
        const boxAspect = bone.w / bone.h
        const cx = bone.x + bone.w / 2
        const cy = bone.y + bone.h / 2
        const newW = aspect >= boxAspect ? bone.w : bone.h * aspect
        const newH = aspect >= boxAspect ? bone.w / aspect : bone.h
        next = {
          ...next,
          x: Math.round((cx - newW / 2) * 10) / 10,
          y: Math.round((cy - newH / 2) * 10) / 10,
          w: Math.round(newW * 10) / 10,
          h: Math.round(newH * 10) / 10
        }
      }
    }
    if (Array.isArray(bone.children) && bone.children.length) {
      next.children = calibrateBones(bone.children, baseDir)
    }
    return next
  })
}

// 使用 Windows 内置 .NET System.Drawing + Add-Type 编译 C# 位图算子，毫秒级完成去白底、投影谷底切分与带安全边距紧密裁切。
const psScript = `
param(
  [string]$InputPath,
  [string]$LayoutJson
)
Add-Type -AssemblyName System.Drawing
$ErrorActionPreference = 'Stop'

if (-not ([System.Management.Automation.PSTypeName]'PetRigImageOps').Type) {
  Add-Type -ReferencedAssemblies 'System.Drawing' -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class PetRigImageOps {
  public static byte[] LockAndRemoveWhiteBg(Bitmap bmp, out int stride) {
    int w = bmp.Width;
    int h = bmp.Height;
    var rect = new Rectangle(0, 0, w, h);
    BitmapData data = bmp.LockBits(rect, ImageLockMode.ReadWrite, PixelFormat.Format32bppArgb);
    stride = data.Stride;
    int len = Math.Abs(stride) * h;
    byte[] buf = new byte[len];
    Marshal.Copy(data.Scan0, buf, 0, len);

    int transparentCorners = 0;
    int[,] corners = { {0, 0}, {w - 1, 0}, {0, h - 1}, {w - 1, h - 1} };
    for (int i = 0; i < 4; i++) {
      int off = corners[i, 1] * stride + corners[i, 0] * 4;
      if (buf[off + 3] < 20) transparentCorners++;
    }

    if (transparentCorners < 2) {
      bool[] visited = new bool[w * h];
      int[] qx = new int[w * h];
      int[] qy = new int[w * h];
      int head = 0, tail = 0;

      for (int x = 0; x < w; x++) {
        TryPush(buf, visited, qx, qy, ref tail, w, h, stride, x, 0);
        TryPush(buf, visited, qx, qy, ref tail, w, h, stride, x, h - 1);
      }
      for (int y = 0; y < h; y++) {
        TryPush(buf, visited, qx, qy, ref tail, w, h, stride, 0, y);
        TryPush(buf, visited, qx, qy, ref tail, w, h, stride, w - 1, y);
      }

      while (head < tail) {
        int x = qx[head];
        int y = qy[head];
        head++;
        int off = y * stride + x * 4;
        buf[off] = 0;
        buf[off + 1] = 0;
        buf[off + 2] = 0;
        buf[off + 3] = 0;
        if (x + 1 < w) TryPush(buf, visited, qx, qy, ref tail, w, h, stride, x + 1, y);
        if (x - 1 >= 0) TryPush(buf, visited, qx, qy, ref tail, w, h, stride, x - 1, y);
        if (y + 1 < h) TryPush(buf, visited, qx, qy, ref tail, w, h, stride, x, y + 1);
        if (y - 1 >= 0) TryPush(buf, visited, qx, qy, ref tail, w, h, stride, x, y - 1);
      }

      Marshal.Copy(buf, 0, data.Scan0, len);
    }

    bmp.UnlockBits(data);
    return buf;
  }

  private static void TryPush(
    byte[] buf, bool[] visited, int[] qx, int[] qy, ref int tail,
    int w, int h, int stride, int x, int y
  ) {
    int idx = y * w + x;
    if (visited[idx]) return;
    int off = y * stride + x * 4;
    byte b = buf[off];
    byte g = buf[off + 1];
    byte r = buf[off + 2];
    byte a = buf[off + 3];
    if (a < 16 || (r >= 242 && g >= 242 && b >= 242)) {
      visited[idx] = true;
      qx[tail] = x;
      qy[tail] = y;
      tail++;
    }
  }

  public static int[] GetAxisProjection(byte[] buf, int stride, int x0, int y0, int x1, int y1, bool isRow) {
    if (isRow) {
      int len = y1 - y0;
      int[] counts = new int[len];
      for (int y = y0; y < y1; y++) {
        int c = 0;
        int rowOff = y * stride;
        for (int x = x0; x < x1; x++) {
          if (buf[rowOff + x * 4 + 3] > 16) c++;
        }
        counts[y - y0] = c;
      }
      return counts;
    } else {
      int len = x1 - x0;
      int[] counts = new int[len];
      for (int y = y0; y < y1; y++) {
        int rowOff = y * stride;
        for (int x = x0; x < x1; x++) {
          if (buf[rowOff + x * 4 + 3] > 16) counts[x - x0]++;
        }
      }
      return counts;
    }
  }

  public static int[] FindTightBounds(byte[] buf, int stride, int imgW, int imgH, int x0, int y0, int x1, int y1, int pad) {
    int minX = x1, minY = y1, maxX = x0 - 1, maxY = y0 - 1;
    for (int y = y0; y < y1; y++) {
      int rowOff = y * stride;
      for (int x = x0; x < x1; x++) {
        if (buf[rowOff + x * 4 + 3] > 16) {
          if (x < minX) minX = x;
          if (y < minY) minY = y;
          if (x > maxX) maxX = x;
          if (y > maxY) maxY = y;
        }
      }
    }
    if (maxX < minX || maxY < minY) return null;
    int rx = Math.Max(0, minX - pad);
    int ry = Math.Max(0, minY - pad);
    int rw = Math.Min(imgW, maxX + 1 + pad) - rx;
    int rh = Math.Min(imgH, maxY + 1 + pad) - ry;
    if (rw <= 0 || rh <= 0) return null;
    return new int[] { rx, ry, rw, rh };
  }
}
'@
}

function Find-DeepestValley([int[]]$counts, [int]$start, [int]$end, [int]$target) {
  $span = [Math]::Max(8, [int][Math]::Floor(($end - $start) * 0.28))
  $lo = [Math]::Max($start + 2, $target - $span)
  $hi = [Math]::Min($end - 2, $target + $span)
  if ($lo -ge $hi) { return [int][Math]::Max($start + 1, [Math]::Min($end - 1, $target)) }
  $bestPos = $target
  $bestScore = [double]::PositiveInfinity
  for ($i = $lo; $i -le $hi; $i++) {
    $score = [double]$counts[$i] + 0.05 * [Math]::Abs($i - $target)
    if ($score -lt $bestScore) {
      $bestScore = $score
      $bestPos = $i
    }
  }
  return $bestPos
}

# 按透明像素投影谷底切分 1D 轴：支持噪点过滤、碎片合并以及粘连区域最深谷底拆分。
function Split-AxisByValleys([int[]]$counts, [int]$expectedCount) {
  $len = $counts.Length
  if ($expectedCount -le 1) {
    return @(, @(0, $len))
  }
  $maxVal = 0
  for ($i = 0; $i -lt $len; $i++) {
    if ($counts[$i] -gt $maxVal) { $maxVal = $counts[$i] }
  }
  if ($maxVal -eq 0) {
    $fallback = @()
    for ($k = 0; $k -lt $expectedCount; $k++) {
      $s = [int][Math]::Floor($k * $len / $expectedCount)
      $e = [int][Math]::Floor(($k + 1) * $len / $expectedCount)
      $fallback += , @($s, $e)
    }
    return $fallback
  }

  $noiseMin = [Math]::Max(2, [int][Math]::Floor($maxVal * 0.015))
  $rawSegs = New-Object 'System.Collections.Generic.List[object]'
  $inSeg = $false
  $segStart = 0
  $segMass = 0
  for ($i = 0; $i -lt $len; $i++) {
    if ($counts[$i] -ge $noiseMin) {
      if (-not $inSeg) {
        $inSeg = $true
        $segStart = $i
        $segMass = 0
      }
      $segMass += $counts[$i]
    } elseif ($inSeg) {
      $rawSegs.Add(@{ Start = $segStart; End = $i; Mass = $segMass })
      $inSeg = $false
    }
  }
  if ($inSeg) {
    $rawSegs.Add(@{ Start = $segStart; End = $len; Mass = $segMass })
  }

  # 合并极小透明缝隙（<= 2px），防止虚线/反锯齿断裂误拆。
  $segs = New-Object 'System.Collections.Generic.List[object]'
  foreach ($seg in $rawSegs) {
    if ($segs.Count -gt 0 -and ($seg.Start - $segs[$segs.Count - 1].End) -le 2) {
      $prev = $segs[$segs.Count - 1]
      $prev.End = $seg.End
      $prev.Mass += $seg.Mass
    } else {
      $segs.Add($seg)
    }
  }

  # 过滤极小的孤立杂点。
  $filtered = New-Object 'System.Collections.Generic.List[object]'
  $minMass = [Math]::Max(24, [int][Math]::Floor($maxVal * 0.6))
  foreach ($seg in $segs) {
    $segLen = $seg.End - $seg.Start
    if ($segLen -ge 5 -and $seg.Mass -ge $minMass) {
      $filtered.Add($seg)
    }
  }
  if ($filtered.Count -gt 0) {
    $segs = $filtered
  }

  # 段数多于预期时，优先合并缝隙最小或含极小碎片的相邻段（如漂浮装饰/音符）。
  while ($segs.Count -gt $expectedCount) {
    $bestIdx = 0
    $bestCost = [double]::PositiveInfinity
    for ($i = 0; $i -lt ($segs.Count - 1); $i++) {
      $gap = $segs[$i + 1].Start - $segs[$i].End
      $smallMass = [Math]::Min($segs[$i].Mass, $segs[$i + 1].Mass)
      $cost = $gap + ($smallMass / [Math]::Max(1.0, $maxVal * 12.0))
      if ($cost -lt $bestCost) {
        $bestCost = $cost
        $bestIdx = $i
      }
    }
    $merged = @{
      Start = $segs[$bestIdx].Start
      End = $segs[$bestIdx + 1].End
      Mass = $segs[$bestIdx].Mass + $segs[$bestIdx + 1].Mass
    }
    $segs[$bestIdx] = $merged
    $segs.RemoveAt($bestIdx + 1)
  }

  # 段数少于预期时，在最宽段内的预期比例附近寻找最深投影谷底进行拆分。
  while ($segs.Count -lt $expectedCount) {
    $widestIdx = 0
    $widestLen = -1
    for ($i = 0; $i -lt $segs.Count; $i++) {
      $segLen = $segs[$i].End - $segs[$i].Start
      if ($segLen -gt $widestLen) {
        $widestLen = $segLen
        $widestIdx = $i
      }
    }
    if ($widestLen -lt 8) { break }
    $target = [int][Math]::Floor(($segs[$widestIdx].Start + $segs[$widestIdx].End) / 2)
    $cut = Find-DeepestValley $counts $segs[$widestIdx].Start $segs[$widestIdx].End $target
    $leftMass = 0
    for ($p = $segs[$widestIdx].Start; $p -lt $cut; $p++) { $leftMass += $counts[$p] }
    $rightMass = 0
    for ($p = $cut; $p -lt $segs[$widestIdx].End; $p++) { $rightMass += $counts[$p] }
    $left = @{ Start = $segs[$widestIdx].Start; End = $cut; Mass = $leftMass }
    $right = @{ Start = $cut; End = $segs[$widestIdx].End; Mass = $rightMass }
    $segs[$widestIdx] = $left
    $segs.Insert($widestIdx + 1, $right)
  }

  $ranges = @()
  for ($i = 0; $i -lt $segs.Count; $i++) {
    $rStart = if ($i -eq 0) { 0 } else { [int][Math]::Floor(($segs[$i - 1].End + $segs[$i].Start) / 2) }
    $rEnd = if ($i -eq ($segs.Count - 1)) { $len } else { [int][Math]::Floor(($segs[$i].End + $segs[$i + 1].Start) / 2) }
    $ranges += , @($rStart, $rEnd)
  }
  return $ranges
}

$layout = $LayoutJson | ConvertFrom-Json
$raw = [System.Drawing.Bitmap]::FromFile($InputPath)
$bmp = New-Object System.Drawing.Bitmap($raw.Width, $raw.Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.DrawImage($raw, 0, 0, $raw.Width, $raw.Height)
$g.Dispose()
$raw.Dispose()

[int]$stride = 0
$buf = [PetRigImageOps]::LockAndRemoveWhiteBg($bmp, [ref]$stride)

$rowCounts = [PetRigImageOps]::GetAxisProjection($buf, $stride, 0, 0, $bmp.Width, $bmp.Height, $true)
$rowBands = Split-AxisByValleys $rowCounts $layout.rowGroups.Count

for ($r = 0; $r -lt $layout.rowGroups.Count; $r++) {
  $group = $layout.rowGroups[$r]
  $band = $rowBands[$r]
  $y0 = $band[0]
  $y1 = $band[1]
  $colCounts = [PetRigImageOps]::GetAxisProjection($buf, $stride, 0, $y0, $bmp.Width, $y1, $false)
  $colBands = Split-AxisByValleys $colCounts $group.names.Count
  for ($c = 0; $c -lt $group.names.Count; $c++) {
    $cell = $colBands[$c]
    $bounds = [PetRigImageOps]::FindTightBounds($buf, $stride, $bmp.Width, $bmp.Height, $cell[0], $y0, $cell[1], $y1, 4)
    if ($null -ne $bounds) {
      $rect = New-Object System.Drawing.Rectangle($bounds[0], $bounds[1], $bounds[2], $bounds[3])
      $cropped = $bmp.Clone($rect, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
      $dest = Join-Path $group.outputDir ($group.names[$c] + '.png')
      $cropped.Save($dest, [System.Drawing.Imaging.ImageFormat]::Png)
      $cropped.Dispose()
    }
  }
}

$bmp.Dispose()
`

function buildMonkeyPetConfig(peekMeta = null) {
  const rawBones = [
    {
      id: "leg_l",
      src: "parts/leg_l.png",
      x: 84,
      y: 156,
      w: 40,
      h: 56,
      px: 106,
      py: 162
    },
    {
      id: "leg_r",
      src: "parts/leg_r.png",
      x: 118,
      y: 156,
      w: 42,
      h: 56,
      px: 132,
      py: 162
    },
    {
      id: "torso",
      src: "parts/torso.png",
      x: 82,
      y: 110,
      w: 76,
      h: 74,
      px: 120,
      py: 156,
      children: [
        {
          id: "tail",
          src: "parts/tail.png",
          x: 132,
          y: 122,
          w: 86,
          h: 78,
          px: 142,
          py: 168,
          behindParent: true
        },
        {
          id: "sack",
          src: "parts/sack.png",
          x: 22,
          y: 88,
          w: 94,
          h: 86,
          px: 102,
          py: 128,
          behindParent: true,
          showIn: ["steal"]
        },
        {
          id: "arm_l",
          src: "parts/arm_l.png",
          x: 64,
          y: 114,
          w: 44,
          h: 66,
          px: 96,
          py: 126,
          behindParent: true
        },
        {
          id: "arm_r",
          src: "parts/arm_r.png",
          x: 132,
          y: 112,
          w: 48,
          h: 64,
          px: 144,
          py: 126,
          children: [
            {
              id: "prop",
              src: "",
              x: 148,
              y: 136,
              w: 54,
              h: 48,
              px: 174,
              py: 160,
              showIn: [
                "exercise",
                "drink_coffee",
                "think",
                "use_phone",
                "eat_banana"
              ],
              slots: {
                laptop: "props/laptop.png",
                banana: "props/banana.png",
                coffee: "props/coffee.png",
                notebook: "props/notebook.png",
                phone: "props/phone.png",
                dumbbell: "props/dumbbell.png"
              }
            }
          ]
        },
        {
          id: "head",
          src: "parts/head.png",
          x: 62,
          y: 20,
          w: 116,
          h: 106,
          px: 120,
          py: 112,
          lookAt: { x: 4.5, y: 3, rot: 5 },
          slots: {
            laugh: "expressions/laugh.png",
            blink: "expressions/blink.png",
            focus: "expressions/focus.png",
            dizzy: "expressions/dizzy.png",
            shy: "expressions/shy.png",
            sleepy: "expressions/sleepy.png"
          },
          children: [
            {
              id: "ribbon",
              src: "parts/ribbon.png",
              x: 46,
              y: 52,
              w: 44,
              h: 36,
              px: 82,
              py: 70,
              behindParent: true
            }
          ]
        }
      ]
    }
  ]

  return {
    schemaVersion: 2,
    id: "monkey_thief",
    name: "怪盗小猴子",
    description:
      "招牌怪盗小猴子，支持 60fps 父子层级骨骼联动、弹簧物理回弹、自然眨眼与 24 套互动动作。",
    canvas: [240, 240],
    previewSrc: "poses/idle.png",
    bones: calibrateBones(rawBones, petDir),
    triggers: {
      idle: "idle",
      drag: "drag_hold",
      shake_dizzy: "dizzy",
      poke_combo: "celebrate",
      hover: "salute",
      edge_peek: "peek",
      ai_think: "think",
      ai_reply: "think",
      ai_work: "work_laptop",
      ai_done: "celebrate",
      care_play: "jump",
      care_rest: "sleep",
      care_feed: "eat_banana",
      care_pet: "shy"
    },
    actions: [
      {
        id: "idle",
        name: "待机",
        mode: "rig",
        poseSrc: "poses/idle.png",
        tracks: {
          torso: {
            y: { wave: "sin", freq: 2.1, amp: 1.6, harmonicAmp: 0.5 },
            rot: { wave: "sin", freq: 1.2, amp: 1.6, harmonicAmp: 0.6 }
          },
          arm_l: { rot: { wave: "sin", freq: 2.1, amp: 3.5, phase: -0.4 } },
          arm_r: { rot: { wave: "sin", freq: 2.1, amp: -3.5, phase: -0.4 } },
          head: {
            rot: {
              wave: "sin",
              freq: 1.4,
              amp: 2.6,
              phase: -0.5,
              harmonicAmp: 1.1
            }
          },
          ribbon: {
            rot: {
              wave: "sin",
              freq: 2.8,
              amp: 7,
              phase: -0.8,
              harmonicAmp: 2.5
            }
          },
          tail: {
            rot: {
              wave: "sin",
              freq: 2.4,
              amp: 12,
              phase: -1.1,
              harmonicAmp: 3.5
            }
          }
        }
      },
      {
        id: "greeting",
        name: "打招呼",
        mode: "rig",
        poseSrc: "poses/greeting.png",
        slots: { head: "laugh" },
        particle: "sparkle",
        weight: 10,
        duration: [3200, 4800],
        tracks: {
          root: { y: { wave: "absSin", freq: 5.2, amp: -5 } },
          torso: {
            y: { wave: "absSin", freq: 5.2, amp: -2 },
            rot: { wave: "sin", freq: 5.2, amp: 3.5, base: -3 }
          },
          head: { rot: { wave: "sin", freq: 5.2, amp: 5.5, phase: -0.4 } },
          arm_l: { rot: { wave: "sin", freq: 5.2, amp: 6, base: 12 } },
          arm_r: { rot: { wave: "sin", freq: 10.5, amp: 22, base: -116 } },
          ribbon: { rot: { wave: "sin", freq: 5.2, amp: 12, phase: -0.9 } },
          tail: { rot: { wave: "sin", freq: 6.4, amp: 18, phase: -0.8 } }
        }
      },
      {
        id: "steal",
        name: "偷香蕉",
        mode: "rig",
        poseSrc: "poses/steal.png",
        weight: 11,
        duration: [3600, 5600],
        tracks: {
          root: { y: { wave: "absSin", freq: 5.6, amp: -4.5, base: 3 } },
          torso: {
            y: { wave: "absSin", freq: 5.6, amp: -1.8, base: 2 },
            rot: { wave: "sin", freq: 5.6, amp: 3.2, base: 9 }
          },
          leg_l: { rot: { wave: "sin", freq: 5.6, amp: 24 } },
          leg_r: { rot: { wave: "sin", freq: 5.6, amp: -24 } },
          arm_l: { rot: { wave: "sin", freq: 5.6, amp: -10, base: -16 } },
          arm_r: { rot: { wave: "sin", freq: 5.6, amp: 6, base: -46 } },
          sack: {
            rot: { wave: "sin", freq: 5.6, amp: 9, phase: -0.7, base: -6 }
          },
          head: { rot: { wave: "sin", freq: 2.8, amp: 5.5, base: -8 } },
          ribbon: {
            rot: { wave: "sin", freq: 5.6, amp: 10, phase: -0.9, base: -8 }
          },
          tail: { rot: { wave: "sin", freq: 5.6, amp: 16, phase: -1.1 } }
        }
      },
      {
        id: "salute",
        name: "敬礼",
        mode: "rig",
        poseSrc: "poses/salute.png",
        slots: { head: "focus" },
        weight: 8,
        duration: [2800, 4200],
        tracks: {
          torso: {
            y: {
              period: 2.8,
              keyframes: [
                { at: 0, value: 0 },
                { at: 0.12, value: 2.5 },
                { at: 0.28, value: -3, ease: "easeOutBack" },
                { at: 0.45, value: -1.5 },
                { at: 1, value: 0 }
              ]
            },
            rot: -2
          },
          head: { rot: -2.5 },
          arm_l: { rot: 8 },
          arm_r: {
            rot: {
              period: 2.8,
              keyframes: [
                { at: 0, value: -8 },
                { at: 0.24, value: -116, ease: "easeOutBack" },
                { at: 0.78, value: -112 },
                { at: 1, value: -114 }
              ]
            }
          },
          ribbon: { rot: { wave: "sin", freq: 2.6, amp: 6, phase: -0.6 } },
          tail: { rot: { wave: "sin", freq: 2.8, amp: 9 } }
        }
      },
      {
        id: "walk",
        name: "走路",
        mode: "rig",
        poseSrc: "poses/walk.png",
        weight: 12,
        duration: [3600, 5600],
        tracks: {
          root: { y: { wave: "absSin", freq: 6.8, amp: -5.5 } },
          torso: {
            y: { wave: "absSin", freq: 6.8, amp: -1.8 },
            rot: { wave: "sin", freq: 6.8, amp: 3.8, base: 2 }
          },
          leg_l: { rot: { wave: "sin", freq: 6.8, amp: 26 } },
          leg_r: { rot: { wave: "sin", freq: 6.8, amp: -26 } },
          arm_l: { rot: { wave: "sin", freq: 6.8, amp: -24 } },
          arm_r: { rot: { wave: "sin", freq: 6.8, amp: 24 } },
          head: { rot: { wave: "sin", freq: 6.8, amp: -3.5, phase: -0.3 } },
          ribbon: {
            rot: { wave: "sin", freq: 6.8, amp: 12, phase: -0.9, base: -10 }
          },
          tail: { rot: { wave: "sin", freq: 6.8, amp: 18, phase: -1.1 } }
        }
      },
      {
        id: "run",
        name: "跑步",
        mode: "rig",
        poseSrc: "poses/run.png",
        slots: { head: "laugh" },
        particle: "sparkle",
        weight: 7,
        duration: [3000, 4600],
        tracks: {
          root: { y: { wave: "absSin", freq: 11.4, amp: -9.5 } },
          torso: {
            y: { wave: "absSin", freq: 11.4, amp: -2.5 },
            rot: { wave: "sin", freq: 11.4, amp: 4.2, base: 10 }
          },
          leg_l: { rot: { wave: "sin", freq: 11.4, amp: 38 } },
          leg_r: { rot: { wave: "sin", freq: 11.4, amp: -38 } },
          arm_l: { rot: { wave: "sin", freq: 11.4, amp: -36, base: -8 } },
          arm_r: { rot: { wave: "sin", freq: 11.4, amp: 36, base: 8 } },
          head: { rot: { wave: "sin", freq: 11.4, amp: -4, base: -6 } },
          ribbon: {
            rot: { wave: "sin", freq: 11.4, amp: 16, phase: -0.9, base: -22 }
          },
          tail: {
            rot: { wave: "sin", freq: 11.4, amp: 22, phase: -1.1, base: -14 }
          }
        }
      },
      {
        id: "exercise",
        name: "锻炼",
        mode: "rig",
        poseSrc: "poses/exercise.png",
        slots: { head: "focus", prop: "dumbbell" },
        particle: "sweat",
        weight: 8,
        duration: [3800, 5800],
        tracks: {
          root: {
            y: { wave: "halfSin", freq: 5.4, amp: -4.5 },
            scaleX: { wave: "halfSin", freq: 5.4, amp: -0.025, base: 1.015 },
            scaleY: { wave: "halfSin", freq: 5.4, amp: 0.03, base: 0.985 }
          },
          torso: {
            y: { wave: "halfSin", freq: 5.4, amp: -1.6 },
            rot: { wave: "halfSin", freq: 5.4, amp: -4.5, base: 2 }
          },
          arm_l: { rot: { wave: "halfSin", freq: 5.4, amp: 14, base: 12 } },
          arm_r: {
            rot: {
              period: 1.16,
              keyframes: [
                { at: 0, value: -12 },
                { at: 0.42, value: -74, ease: "easeOutBack" },
                { at: 0.56, value: -72 },
                { at: 1, value: -12 }
              ]
            }
          },
          prop: {
            rot: {
              period: 1.16,
              keyframes: [
                { at: 0, value: 8 },
                { at: 0.42, value: 36 },
                { at: 0.56, value: 34 },
                { at: 1, value: 8 }
              ]
            }
          },
          head: { rot: { wave: "halfSin", freq: 5.4, amp: 4, base: -2 } },
          ribbon: { rot: { wave: "sin", freq: 5.4, amp: 11, phase: -0.8 } },
          tail: { rot: { wave: "sin", freq: 5.4, amp: 14, phase: -1 } }
        }
      },
      {
        id: "drink_coffee",
        name: "喝咖啡",
        mode: "rig",
        poseSrc: "poses/drink_coffee.png",
        slots: { prop: "coffee" },
        weight: 9,
        duration: [4200, 6400],
        tracks: {
          torso: {
            y: { wave: "sin", freq: 1.5, amp: 1.3 },
            rot: {
              period: 4.2,
              keyframes: [
                { at: 0, value: 0 },
                { at: 0.25, value: -2.2 },
                { at: 0.52, value: -2.5 },
                { at: 0.78, value: 1.5 },
                { at: 1, value: 0 }
              ]
            }
          },
          arm_l: { rot: { wave: "sin", freq: 1.5, amp: 3.5, base: 8 } },
          arm_r: {
            rot: {
              period: 4.2,
              keyframes: [
                { at: 0, value: -20 },
                { at: 0.24, value: -58, ease: "easeOutBack" },
                { at: 0.54, value: -60 },
                { at: 0.76, value: -20 },
                { at: 1, value: -20 }
              ]
            }
          },
          prop: {
            rot: {
              period: 4.2,
              keyframes: [
                { at: 0, value: 18 },
                { at: 0.24, value: 48 },
                { at: 0.42, value: 40 },
                { at: 0.54, value: 46 },
                { at: 0.76, value: 18 },
                { at: 1, value: 18 }
              ]
            }
          },
          head: {
            rot: {
              period: 4.2,
              keyframes: [
                { at: 0, value: 0 },
                { at: 0.28, value: -5.5 },
                { at: 0.54, value: -6 },
                { at: 0.78, value: 3.5 },
                { at: 1, value: 0 }
              ]
            }
          },
          ribbon: {
            rot: { wave: "sin", freq: 2.1, amp: 6, phase: -0.7, harmonicAmp: 2 }
          },
          tail: {
            rot: { wave: "sin", freq: 1.9, amp: 10, phase: -1, harmonicAmp: 3 }
          }
        }
      },
      {
        id: "work",
        name: "工作",
        mode: "pose",
        poseSrc: "poses/work.png",
        weight: 9,
        duration: [4400, 6800],
        tracks: {
          root: {
            y: { wave: "sin", freq: 3.4, amp: 1.6 },
            rot: { wave: "sin", freq: 1.9, amp: 2.4 }
          }
        }
      },
      {
        id: "work_laptop",
        name: "用电脑",
        mode: "pose",
        poseSrc: "poses/work_laptop.png",
        weight: 9,
        duration: [4600, 7000],
        tracks: {
          root: {
            y: { wave: "absSin", freq: 8.4, amp: -1.8 },
            rot: { wave: "sin", freq: 2.4, amp: 2 }
          }
        }
      },
      {
        id: "think",
        name: "思考",
        mode: "rig",
        poseSrc: "poses/think.png",
        slots: { head: "focus", prop: "notebook" },
        particle: "question",
        weight: 10,
        duration: [3600, 5400],
        tracks: {
          torso: {
            y: { wave: "sin", freq: 1.6, amp: 1.2 },
            rot: {
              period: 3.8,
              keyframes: [
                { at: 0, value: 0 },
                { at: 0.24, value: 3.2 },
                { at: 0.56, value: 3.2 },
                { at: 0.8, value: -2.4 },
                { at: 1, value: 0 }
              ]
            }
          },
          arm_l: { rot: { wave: "sin", freq: 2.2, amp: 5, base: 40 } },
          arm_r: { rot: { wave: "sin", freq: 1.9, amp: 4.5, base: -34 } },
          prop: { rot: { wave: "sin", freq: 1.9, amp: -3.5, base: 26 } },
          head: {
            rot: {
              period: 3.8,
              keyframes: [
                { at: 0, value: 0 },
                { at: 0.24, value: 8.5, ease: "easeOutBack" },
                { at: 0.56, value: 8.5 },
                { at: 0.8, value: -6.5, ease: "easeOutBack" },
                { at: 1, value: 0 }
              ]
            }
          },
          ribbon: {
            rot: {
              wave: "sin",
              freq: 2.4,
              amp: 7,
              phase: -0.8,
              harmonicAmp: 2.2
            }
          },
          tail: {
            rot: {
              wave: "sin",
              freq: 1.8,
              amp: 11,
              phase: -1.1,
              harmonicAmp: 3.5
            }
          }
        }
      },
      peekMeta
        ? {
            id: "peek",
            name: "偷看",
            mode: "pose",
            poseSrc: "poses/peek_actor.png",
            staticOverlaySrc: "poses/peek_wall.png",
            overlaySize: [peekMeta.width, peekMeta.height],
            overlayClipX: peekMeta.splitX,
            tracks: {
              root: {
                // 卡通探头节奏：蓄力轻晃 → 缩身躲藏 → 半露偷瞄 → 弹性探出回弹 → 好奇张望
                x: {
                  period: 5.4,
                  keyframes: [
                    { at: 0.0, value: 0 },
                    { at: 0.08, value: 0 },
                    { at: 0.14, value: 9 },
                    {
                      at: 0.28,
                      value: -(peekMeta.width - peekMeta.splitX + 16)
                    },
                    {
                      at: 0.42,
                      value: -(peekMeta.width - peekMeta.splitX + 16)
                    },
                    { at: 0.5, value: -56 },
                    { at: 0.57, value: -52 },
                    { at: 0.65, value: 12 },
                    { at: 0.72, value: -3 },
                    { at: 0.8, value: 0 },
                    { at: 0.9, value: 5 },
                    { at: 1.0, value: 0 }
                  ]
                },
                y: {
                  period: 5.4,
                  keyframes: [
                    { at: 0.0, value: 0 },
                    { at: 0.08, value: -2 },
                    { at: 0.14, value: 5 },
                    { at: 0.28, value: 14 },
                    { at: 0.42, value: 14 },
                    { at: 0.5, value: 6 },
                    { at: 0.57, value: 4 },
                    { at: 0.65, value: -6 },
                    { at: 0.72, value: 2 },
                    { at: 0.8, value: 0 },
                    { at: 0.9, value: -3.5 },
                    { at: 1.0, value: 0 }
                  ]
                },
                rot: {
                  period: 5.4,
                  keyframes: [
                    { at: 0.0, value: 2 },
                    { at: 0.08, value: 2.5 },
                    { at: 0.14, value: 5.5 },
                    { at: 0.28, value: -14 },
                    { at: 0.42, value: -14 },
                    { at: 0.5, value: -4.5 },
                    { at: 0.57, value: -1.5 },
                    { at: 0.65, value: 6.5 },
                    { at: 0.72, value: -1.5 },
                    { at: 0.8, value: 2 },
                    { at: 0.9, value: 4.5 },
                    { at: 1.0, value: 2 }
                  ]
                },
                scaleX: {
                  period: 5.4,
                  keyframes: [
                    { at: 0.0, value: 1 },
                    { at: 0.08, value: 1 },
                    { at: 0.14, value: 0.96 },
                    { at: 0.28, value: 0.88 },
                    { at: 0.42, value: 0.88 },
                    { at: 0.5, value: 0.96 },
                    { at: 0.57, value: 0.98 },
                    { at: 0.65, value: 1.06 },
                    { at: 0.72, value: 0.98 },
                    { at: 0.8, value: 1 },
                    { at: 0.9, value: 1.02 },
                    { at: 1.0, value: 1 }
                  ]
                },
                scaleY: {
                  period: 5.4,
                  keyframes: [
                    { at: 0.0, value: 1 },
                    { at: 0.08, value: 1.01 },
                    { at: 0.14, value: 1.04 },
                    { at: 0.28, value: 1.05 },
                    { at: 0.42, value: 1.05 },
                    { at: 0.5, value: 1.02 },
                    { at: 0.57, value: 1.01 },
                    { at: 0.65, value: 0.95 },
                    { at: 0.72, value: 1.02 },
                    { at: 0.8, value: 1 },
                    { at: 0.9, value: 0.99 },
                    { at: 1.0, value: 1 }
                  ]
                }
              }
            }
          }
        : {
            id: "peek",
            name: "偷看",
            mode: "pose",
            poseSrc: "poses/peek.png",
            tracks: {
              root: {
                x: { wave: "sin", freq: 1.9, amp: 3 },
                rot: { wave: "sin", freq: 1.9, amp: 2.5 }
              }
            }
          },
      {
        id: "jump",
        name: "开心",
        mode: "rig",
        poseSrc: "poses/jump.png",
        slots: { head: "laugh" },
        particle: "sparkle",
        weight: 7,
        duration: [2600, 3800],
        tracks: {
          root: {
            y: { wave: "absSin", freq: 6.2, amp: -18 },
            scaleX: { wave: "absSin", freq: 6.2, amp: -0.06, base: 1.04 },
            scaleY: { wave: "absSin", freq: 6.2, amp: 0.07, base: 0.95 }
          },
          torso: { rot: { wave: "sin", freq: 6.2, amp: 5 } },
          leg_l: { rot: { wave: "absSin", freq: 6.2, amp: 18 } },
          leg_r: { rot: { wave: "absSin", freq: 6.2, amp: -18 } },
          arm_l: { rot: { wave: "absSin", freq: 6.2, amp: 42, base: 78 } },
          arm_r: { rot: { wave: "absSin", freq: 6.2, amp: -42, base: -78 } },
          head: { rot: { wave: "sin", freq: 6.2, amp: -4.5, phase: -0.4 } },
          ribbon: { rot: { wave: "sin", freq: 6.2, amp: 15, phase: -0.9 } },
          tail: { rot: { wave: "sin", freq: 6.2, amp: 20, phase: -1 } }
        }
      },
      {
        id: "celebrate",
        name: "庆祝",
        mode: "rig",
        poseSrc: "poses/celebrate.png",
        slots: { head: "laugh" },
        particle: "confetti",
        tracks: {
          root: {
            y: { wave: "absSin", freq: 7.2, amp: -14 },
            scaleX: { wave: "absSin", freq: 7.2, amp: -0.045, base: 1.035 },
            scaleY: { wave: "absSin", freq: 7.2, amp: 0.055, base: 0.965 }
          },
          torso: { rot: { wave: "sin", freq: 3.6, amp: 6.5 } },
          leg_l: { rot: { wave: "sin", freq: 7.2, amp: 16 } },
          leg_r: { rot: { wave: "sin", freq: 7.2, amp: -16 } },
          arm_l: { rot: { wave: "sin", freq: 7.2, amp: 26, base: 108 } },
          arm_r: { rot: { wave: "sin", freq: 7.2, amp: 26, base: -108 } },
          head: { rot: { wave: "sin", freq: 7.2, amp: 7, phase: -0.3 } },
          ribbon: { rot: { wave: "sin", freq: 7.2, amp: 18, phase: -0.8 } },
          tail: { rot: { wave: "sin", freq: 7.2, amp: 24, phase: -1 } }
        }
      },
      {
        id: "sleep",
        name: "睡觉",
        mode: "pose",
        poseSrc: "poses/sleep.png",
        blink: false,
        particle: "zzz",
        weight: 5,
        duration: [7000, 11000],
        next: "wake_up",
        boostWhen: ["low_energy", "late_night"],
        tracks: {
          root: {
            y: { wave: "sin", freq: 1.3, amp: 1.8, base: 4 },
            scaleX: { wave: "sin", freq: 1.3, amp: 0.032, base: 1 },
            scaleY: { wave: "sin", freq: 1.3, amp: -0.028, base: 1 }
          }
        }
      },
      {
        id: "wake_up",
        name: "醒来",
        mode: "pose",
        poseSrc: "poses/wake_up.png",
        particle: "sparkle",
        duration: [2600, 3400],
        tracks: {
          root: {
            y: {
              period: 2.6,
              keyframes: [
                { at: 0.0, value: 4 },
                { at: 0.2, value: 6 },
                { at: 0.45, value: -8 },
                { at: 0.65, value: -6 },
                { at: 0.85, value: 1 },
                { at: 1.0, value: 0 }
              ]
            },
            rot: {
              period: 2.6,
              keyframes: [
                { at: 0.0, value: 0 },
                { at: 0.2, value: -2 },
                { at: 0.45, value: 3 },
                { at: 0.65, value: -3 },
                { at: 1.0, value: 0 }
              ]
            },
            scaleX: {
              period: 2.6,
              keyframes: [
                { at: 0.0, value: 1.02 },
                { at: 0.2, value: 1.06 },
                { at: 0.45, value: 0.94 },
                { at: 0.65, value: 0.96 },
                { at: 0.85, value: 1.02 },
                { at: 1.0, value: 1 }
              ]
            },
            scaleY: {
              period: 2.6,
              keyframes: [
                { at: 0.0, value: 0.98 },
                { at: 0.2, value: 0.94 },
                { at: 0.45, value: 1.09 },
                { at: 0.65, value: 1.06 },
                { at: 0.85, value: 0.98 },
                { at: 1.0, value: 1 }
              ]
            }
          }
        }
      },
      {
        id: "read_book",
        name: "看书",
        mode: "pose",
        poseSrc: "poses/read_book.png",
        weight: 11,
        duration: [4800, 7600],
        tracks: {
          root: {
            y: { wave: "sin", freq: 1.9, amp: 1.4 },
            rot: { wave: "sin", freq: 1.6, amp: 2.2 }
          }
        }
      },
      {
        id: "use_phone",
        name: "玩手机",
        mode: "rig",
        poseSrc: "poses/use_phone.png",
        slots: { head: "focus", prop: "phone" },
        weight: 11,
        duration: [4500, 7200],
        tracks: {
          torso: {
            y: { wave: "sin", freq: 1.7, amp: 1.2 },
            rot: {
              wave: "sin",
              freq: 1.3,
              amp: 1.8,
              base: 2.5,
              harmonicAmp: 0.6
            }
          },
          arm_l: {
            rot: {
              period: 2.8,
              keyframes: [
                { at: 0, value: 34 },
                { at: 0.16, value: 44, ease: "easeOutBack" },
                { at: 0.28, value: 35 },
                { at: 0.42, value: 42 },
                { at: 0.56, value: 34 },
                { at: 1, value: 34 }
              ]
            }
          },
          arm_r: { rot: { wave: "sin", freq: 1.7, amp: 2.6, base: -44 } },
          prop: { rot: { wave: "sin", freq: 1.7, amp: -2.2, base: 34 } },
          head: {
            rot: {
              period: 3.4,
              keyframes: [
                { at: 0, value: 5 },
                { at: 0.3, value: 8.5 },
                { at: 0.58, value: 4 },
                { at: 0.82, value: 7.5 },
                { at: 1, value: 5 }
              ]
            }
          },
          ribbon: {
            rot: {
              wave: "sin",
              freq: 2.3,
              amp: 6.5,
              phase: -0.7,
              harmonicAmp: 2
            }
          },
          tail: {
            rot: { wave: "sin", freq: 2, amp: 11, phase: -1, harmonicAmp: 3 }
          }
        }
      },
      {
        id: "eat_banana",
        name: "吃香蕉",
        mode: "rig",
        poseSrc: "poses/eat_banana.png",
        slots: { head: "laugh", prop: "banana" },
        particle: "heart",
        weight: 10,
        duration: [4200, 6400],
        boostWhen: ["low_satiety"],
        tracks: {
          root: { y: { wave: "absSin", freq: 6.2, amp: -2.4 } },
          torso: { rot: { wave: "sin", freq: 3.1, amp: 2.8 } },
          arm_l: { rot: { wave: "sin", freq: 3.1, amp: 7, base: 10 } },
          arm_r: {
            rot: {
              period: 2.6,
              keyframes: [
                { at: 0, value: -26 },
                { at: 0.24, value: -64, ease: "easeOutBack" },
                { at: 0.42, value: -56 },
                { at: 0.56, value: -63 },
                { at: 0.78, value: -26 },
                { at: 1, value: -26 }
              ]
            }
          },
          prop: {
            rot: {
              period: 2.6,
              keyframes: [
                { at: 0, value: 18 },
                { at: 0.24, value: 42 },
                { at: 0.42, value: 34 },
                { at: 0.56, value: 40 },
                { at: 0.78, value: 18 },
                { at: 1, value: 18 }
              ]
            }
          },
          head: {
            y: { wave: "absSin", freq: 6.8, amp: 1.8 },
            rot: {
              period: 2.6,
              keyframes: [
                { at: 0, value: 0 },
                { at: 0.24, value: -6 },
                { at: 0.44, value: -2 },
                { at: 0.58, value: -5.5 },
                { at: 0.8, value: 3 },
                { at: 1, value: 0 }
              ]
            }
          },
          ribbon: { rot: { wave: "sin", freq: 6.2, amp: 10, phase: -0.8 } },
          tail: { rot: { wave: "sin", freq: 6.2, amp: 16, phase: -1 } }
        }
      },
      {
        id: "listen_music",
        name: "听音乐",
        mode: "pose",
        poseSrc: "poses/listen_music.png",
        blink: false,
        particle: "note",
        weight: 10,
        duration: [4600, 7200],
        tracks: {
          root: {
            y: { wave: "absSin", freq: 6.4, amp: -6.5 },
            rot: { wave: "sin", freq: 3.2, amp: 6.5 },
            scaleX: { wave: "absSin", freq: 6.4, amp: -0.025, base: 1.015 },
            scaleY: { wave: "absSin", freq: 6.4, amp: 0.028, base: 0.985 }
          }
        }
      },
      {
        id: "drag_hold",
        name: "被拎起",
        mode: "pose",
        poseSrc: "poses/drag_hold.png",
        particle: "sweat",
        tracks: {
          root: {
            y: { wave: "sin", freq: 6.6, amp: 3, base: -4 },
            rot: { wave: "sin", freq: 5.8, amp: 7.5 },
            scaleY: { wave: "sin", freq: 6.6, amp: 0.02, base: 1.03 }
          }
        }
      },
      {
        id: "dizzy",
        name: "晕头转向",
        mode: "pose",
        poseSrc: "poses/dizzy.png",
        blink: false,
        particle: "stars",
        tracks: {
          root: {
            x: { wave: "sin", freq: 7.2, amp: 6 },
            y: { wave: "cos", freq: 3.6, amp: 3 },
            rot: { wave: "sin", freq: 7.2, amp: 10 }
          }
        }
      },
      {
        id: "shy",
        name: "害羞",
        mode: "pose",
        poseSrc: "poses/shy.png",
        particle: "heart",
        tracks: {
          root: {
            rot: { wave: "sin", freq: 4.2, amp: 5.5 },
            scaleX: { wave: "sin", freq: 4.2, amp: 0.02, base: 0.98 },
            scaleY: { wave: "sin", freq: 4.2, amp: -0.02, base: 1.01 }
          }
        }
      },
      {
        id: "angry_pout",
        name: "气鼓鼓",
        mode: "pose",
        poseSrc: "poses/angry_pout.png",
        weight: 3,
        duration: [3200, 4600],
        boostWhen: ["low_mood"],
        tracks: {
          root: {
            y: {
              period: 1.8,
              keyframes: [
                { at: 0.0, value: 0 },
                { at: 0.2, value: -3 },
                { at: 0.4, value: 2 },
                { at: 0.52, value: -4 },
                { at: 0.65, value: 1 },
                { at: 1.0, value: 0 }
              ]
            },
            scaleX: {
              period: 1.8,
              keyframes: [
                { at: 0.0, value: 1 },
                { at: 0.25, value: 1.06 },
                { at: 0.52, value: 0.96 },
                { at: 0.65, value: 1.04 },
                { at: 1.0, value: 1 }
              ]
            },
            scaleY: {
              period: 1.8,
              keyframes: [
                { at: 0.0, value: 1 },
                { at: 0.25, value: 0.95 },
                { at: 0.52, value: 1.04 },
                { at: 0.65, value: 0.96 },
                { at: 1.0, value: 1 }
              ]
            },
            x: { wave: "sin", freq: 18, amp: 1.4 }
          }
        }
      }
    ]
  }
}

function collectMissingAssets(config, baseDir) {
  const missing = []
  const checkRel = (relPath) => {
    if (!relPath) return
    const full = path.join(baseDir, relPath)
    if (!fs.existsSync(full)) missing.push(relPath)
  }
  const walkBones = (bones = []) => {
    for (const bone of bones) {
      checkRel(bone.src)
      if (bone.slots && typeof bone.slots === "object") {
        for (const rel of Object.values(bone.slots)) checkRel(rel)
      }
      if (Array.isArray(bone.children)) walkBones(bone.children)
    }
  }
  walkBones(config.bones)
  for (const act of config.actions || []) {
    checkRel(act.poseSrc)
    checkRel(act.staticOverlaySrc)
  }
  return missing
}

function runSlice(inputPath, item) {
  const tmpScript = path.join(petDir, ".slice-tmp.ps1")
  const layout = {
    rowGroups: item.rowGroups.map((group) => ({
      names: group.names,
      outputDir: path.join(petDir, group.outDir)
    }))
  }
  // 写入 UTF-8 BOM，避免 Windows PowerShell 5.1 按系统默认编码误读中文注释。
  fs.writeFileSync(tmpScript, `\uFEFF${psScript}`, "utf8")
  try {
    const args = [
      "-NoProfile",
      "-ExecutionPolicy",
      "Bypass",
      "-File",
      tmpScript,
      "-InputPath",
      inputPath,
      "-LayoutJson",
      JSON.stringify(layout)
    ]
    execFileSync("powershell", args, { stdio: "inherit" })
  } finally {
    if (fs.existsSync(tmpScript)) fs.unlinkSync(tmpScript)
  }
}

function splitPeekAssets() {
  const peekSrc = path.join(petDir, "poses", "peek.png")
  if (!fs.existsSync(peekSrc)) return null
  const wallPath = path.join(petDir, "poses", "peek_wall.png")
  const actorPath = path.join(petDir, "poses", "peek_actor.png")
  const tmpScript = path.join(petDir, ".split-peek-tmp.ps1")
  const splitScript = `
param([string]$Src, [string]$Wall, [string]$Actor)
Add-Type -AssemblyName System.Drawing
$ErrorActionPreference = 'Stop'
Add-Type -ReferencedAssemblies 'System.Drawing' -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class PeekSplitter {
  public static int[] Split(string srcPath, string wallPath, string actorPath) {
    using (var raw = new Bitmap(srcPath)) {
      int w = raw.Width;
      int h = raw.Height;
      using (var wall = new Bitmap(w, h, PixelFormat.Format32bppArgb))
      using (var actor = new Bitmap(w, h, PixelFormat.Format32bppArgb)) {
        using (var gw = Graphics.FromImage(wall)) gw.DrawImage(raw, 0, 0, w, h);
        using (var ga = Graphics.FromImage(actor)) ga.DrawImage(raw, 0, 0, w, h);
        var rect = new Rectangle(0, 0, w, h);
        var dw = wall.LockBits(rect, ImageLockMode.ReadWrite, PixelFormat.Format32bppArgb);
        var da = actor.LockBits(rect, ImageLockMode.ReadWrite, PixelFormat.Format32bppArgb);
        int len = Math.Abs(dw.Stride) * h;
        byte[] bw = new byte[len];
        byte[] ba = new byte[len];
        Marshal.Copy(dw.Scan0, bw, 0, len);
        Marshal.Copy(da.Scan0, ba, 0, len);

        var edges = new List<int>();
        for (int y = 0; y < h; y++) {
          bool cleanRow = (y >= 10 && y <= Math.Min(55, h / 4)) || (y >= Math.Max(h - 35, h * 3 / 4) && y <= h - 6);
          if (!cleanRow) continue;
          int rowOff = y * dw.Stride;
          int started = -1;
          for (int x = 0; x < w / 2; x++) {
            if (bw[rowOff + x * 4 + 3] > 200) { started = x; break; }
          }
          if (started < 0) continue;
          for (int x = started + 20; x < w * 3 / 5; x++) {
            if (bw[rowOff + x * 4 + 3] < 40) { edges.Add(x); break; }
          }
        }
        int splitX = (int)Math.Round(w * 0.364);
        if (edges.Count > 0) {
          edges.Sort();
          splitX = Math.Max(1, edges[edges.Count / 2] - 1);
        }

        // 先按 splitX 拆分两层：墙面层保留 [0, splitX)，角色层保留 [splitX + 1, w)，避免角色层带上墙边 1px 残线。
        int actorStart = Math.Min(w - 1, splitX + 1);
        for (int y = 0; y < h; y++) {
          int rowOff = y * dw.Stride;
          for (int x = 0; x < w; x++) {
            int off = rowOff + x * 4;
            if (x >= splitX) {
              bw[off] = 0; bw[off + 1] = 0; bw[off + 2] = 0; bw[off + 3] = 0;
            }
            if (x < actorStart) {
              ba[off] = 0; ba[off + 1] = 0; ba[off + 2] = 0; ba[off + 3] = 0;
            }
          }
        }

        // 若墙面层右侧出现扒墙手指（浅杏色高亮像素），按砖墙约 60px 双层周期整行克隆上方干净砖墙覆盖，避免产生竖向拼接色差。
        int fingerScanLeft = Math.Max(0, splitX - 30);
        int patchLeft = 0;
        int patchRight = splitX;
        int minFingerY = h;
        int maxFingerY = -1;
        for (int y = (int)(h * 0.30); y < (int)(h * 0.78); y++) {
          int rowOff = y * dw.Stride;
          for (int x = fingerScanLeft; x < Math.Max(fingerScanLeft, splitX - 5); x++) {
            int off = rowOff + x * 4;
            if (bw[off + 3] > 128 && bw[off + 2] > 198 && bw[off + 1] > 158 && bw[off] > 105) {
              if (y < minFingerY) minFingerY = y;
              if (y > maxFingerY) maxFingerY = y;
            }
          }
        }
        if (maxFingerY >= minFingerY) {
          // 自动检测砖缝周期（默认 60px 双层交错砖墙）
          int period = 60;
          int cloneStartY = Math.Max(0, minFingerY - 6);
          int cloneEndY = Math.Min(h - 1, maxFingerY + 6);
          int srcBaseY = cloneStartY - period;
          while (srcBaseY < 10) srcBaseY += period;
          byte[] snapshot = (byte[])bw.Clone();
          for (int y = cloneStartY; y <= cloneEndY; y++) {
            int sy = srcBaseY + ((y - cloneStartY) % period);
            if (sy >= cloneStartY) sy = Math.Max(0, sy - period);
            int dRowOff = y * dw.Stride;
            int sRowOff = sy * dw.Stride;
            for (int x = patchLeft; x < patchRight; x++) {
              int dOff = dRowOff + x * 4;
              int sOff = sRowOff + x * 4;
              bw[dOff] = snapshot[sOff];
              bw[dOff + 1] = snapshot[sOff + 1];
              bw[dOff + 2] = snapshot[sOff + 2];
              bw[dOff + 3] = snapshot[sOff + 3];
            }
          }
        }

        // 确保角色层在贴墙边处没有孤立的深棕竖线残影（上下无角色紧邻的孤立暗像素）。
        for (int y = 0; y < h; y++) {
          int rowOff = y * dw.Stride;
          for (int x = actorStart; x < Math.Min(w, actorStart + 2); x++) {
            int nextX = Math.Min(w - 1, x + 2);
            int off = rowOff + x * 4;
            int nOff = rowOff + nextX * 4;
            if (ba[off + 3] > 20 && ba[nOff + 3] < 40) {
              ba[off] = 0; ba[off + 1] = 0; ba[off + 2] = 0; ba[off + 3] = 0;
            }
          }
        }
        Marshal.Copy(bw, 0, dw.Scan0, len);
        Marshal.Copy(ba, 0, da.Scan0, len);
        wall.UnlockBits(dw);
        actor.UnlockBits(da);
        wall.Save(wallPath, ImageFormat.Png);
        actor.Save(actorPath, ImageFormat.Png);
        return new int[] { w, h, splitX };
      }
    }
  }
}
'@
$res = [PeekSplitter]::Split($Src, $Wall, $Actor)
Write-Output "$($res[0]),$($res[1]),$($res[2])"
`
  fs.writeFileSync(tmpScript, `\uFEFF${splitScript}`, "utf8")
  try {
    const out = execFileSync(
      "powershell",
      [
        "-NoProfile",
        "-ExecutionPolicy",
        "Bypass",
        "-File",
        tmpScript,
        "-Src",
        peekSrc,
        "-Wall",
        wallPath,
        "-Actor",
        actorPath
      ],
      { encoding: "utf8" }
    ).trim()
    const [width, height, splitX] = out.split(",").map(Number)
    if (!width || !height || !splitX) return null
    console.log(
      `已拆分偷看图层：poses/peek_wall.png + poses/peek_actor.png (${width}x${height}, splitX=${splitX})`
    )
    return { width, height, splitX }
  } finally {
    if (fs.existsSync(tmpScript)) fs.unlinkSync(tmpScript)
  }
}

function main() {
  for (const sub of ["raw", "parts", "expressions", "props", "poses"]) {
    ensureDir(path.join(petDir, sub))
  }

  let processed = 0
  for (const item of expectedInputs) {
    const filePath = resolveRawFile(item.file)
    if (!filePath) {
      console.log(
        `跳过缺失素材：${path.relative(rootDir, path.join(rawDir, item.file))}`
      )
      continue
    }
    console.log(`正在裁切：${path.relative(rootDir, filePath)}`)
    runSlice(filePath, item)
    processed += 1
  }

  if (processed > 0) {
    const peekMeta = splitPeekAssets()
    const config = buildMonkeyPetConfig(peekMeta)
    const configPath = path.join(petDir, "pet.json")
    fs.writeFileSync(configPath, `${JSON.stringify(config, null, 2)}\n`, "utf8")
    console.log(
      `已完成 ${processed} 张素材切图，并生成 src/assets/pets/monkey_thief/pet.json`
    )

    if (cleanLegacy) {
      const missing = collectMissingAssets(config, petDir)
      if (missing.length > 0) {
        console.warn(
          `跳过清理旧版目录：pet.json 引用的素材尚未齐全（缺少 ${missing.length} 项：${missing.slice(0, 6).join(", ")}）`
        )
      } else if (fs.existsSync(legacyDir)) {
        fs.rmSync(legacyDir, { recursive: true, force: true })
        console.log("已清理旧版 src/assets/pets/monkey_animations/ 目录")
      }
    }
  } else {
    console.log(
      "未在 src/assets/pets/monkey_thief/raw/ 找到原始素材，请先放入 parts.png、expressions.png、poses-1.png、poses-2.png、poses-3.png 后重新执行本脚本。"
    )
  }
}

main()
