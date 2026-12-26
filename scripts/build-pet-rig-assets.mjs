import { execFileSync } from "node:child_process"
import fs from "node:fs"
import path from "node:path"

// 将 5 张原始素材图自动去白底并裁切为独立透明 PNG，输出标准声明式 pet.json（schemaVersion: 2）。
const rootDir = process.cwd()
const petDir = path.join(rootDir, "src/assets/pets/monkey_thief")
const rawDir = path.join(petDir, "raw")

const expectedInputs = [
  {
    key: "parts",
    file: "parts.png",
    mode: "components",
    outDir: "parts",
    names: [
      "head",
      "ribbon",
      "torso",
      "arm_l",
      "arm_r",
      "leg_l",
      "leg_r",
      "tail",
      "sack"
    ]
  },
  {
    key: "expressions",
    file: "expressions.png",
    mode: "expressions_and_props"
  },
  {
    key: "poses1",
    file: "poses-1.png",
    mode: "grid",
    rows: 2,
    cols: 4,
    outDir: "poses",
    names: [
      "idle",
      "greeting",
      "steal",
      "work_laptop",
      "sleep",
      "think",
      "jump",
      "peek"
    ]
  },
  {
    key: "poses2",
    file: "poses-2.png",
    mode: "grid",
    rows: 2,
    cols: 4,
    outDir: "poses",
    names: [
      "walk",
      "run",
      "salute",
      "wake_up",
      "read_book",
      "use_phone",
      "work",
      "exercise"
    ]
  },
  {
    key: "poses3",
    file: "poses-3.png",
    mode: "grid",
    rows: 2,
    cols: 4,
    outDir: "poses",
    names: [
      "drag_hold",
      "dizzy",
      "eat_banana",
      "drink_coffee",
      "listen_music",
      "celebrate",
      "shy",
      "angry_pout"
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

// 使用 Windows 内置 .NET System.Drawing 完成边缘泛洪去白底与紧密裁切，零额外 npm 依赖。
const psScript = `
param(
  [string]$InputPath,
  [string]$Mode,
  [string]$OutputDir,
  [string]$NamesCsv,
  [int]$Rows,
  [int]$Cols,
  [string]$PropsDir
)
Add-Type -AssemblyName System.Drawing

function Remove-WhiteBorderBackground([System.Drawing.Bitmap]$bmp) {
  $w = $bmp.Width
  $h = $bmp.Height
  $corners = @(
    $bmp.GetPixel(0, 0),
    $bmp.GetPixel($w - 1, 0),
    $bmp.GetPixel(0, $h - 1),
    $bmp.GetPixel($w - 1, $h - 1)
  )
  if (($corners | Where-Object { $_.A -lt 20 }).Count -ge 2) {
    return $bmp
  }
  $visited = New-Object 'bool[]' ($w * $h)
  $q = New-Object 'System.Collections.Generic.Queue[int]'
  $tryEnqueue = {
    param($x, $y)
    if ($x -lt 0 -or $x -ge $w -or $y -lt 0 -or $y -ge $h) { return }
    $idx = $y * $w + $x
    if ($visited[$idx]) { return }
    $c = $bmp.GetPixel($x, $y)
    if ($c.A -lt 16 -or ($c.R -ge 242 -and $c.G -ge 242 -and $c.B -ge 242)) {
      $visited[$idx] = $true
      $q.Enqueue($idx)
    }
  }
  for ($x = 0; $x -lt $w; $x++) { & $tryEnqueue $x 0; & $tryEnqueue $x ($h - 1) }
  for ($y = 0; $y -lt $h; $y++) { & $tryEnqueue 0 $y; & $tryEnqueue ($w - 1) $y }
  while ($q.Count -gt 0) {
    $idx = $q.Dequeue()
    $x = $idx % $w
    $y = [int]($idx / $w)
    $bmp.SetPixel($x, $y, [System.Drawing.Color]::FromArgb(0, 0, 0, 0))
    & $tryEnqueue ($x + 1) $y
    & $tryEnqueue ($x - 1) $y
    & $tryEnqueue $x ($y + 1)
    & $tryEnqueue $x ($y - 1)
  }
  return $bmp
}

function Crop-Tight([System.Drawing.Bitmap]$src, [int]$x0, [int]$y0, [int]$cw, [int]$ch, [string]$destPath) {
  $minX = $x0 + $cw
  $minY = $y0 + $ch
  $maxX = $x0 - 1
  $maxY = $y0 - 1
  for ($y = $y0; $y -lt ($y0 + $ch); $y++) {
    for ($x = $x0; $x -lt ($x0 + $cw); $x++) {
      if ($src.GetPixel($x, $y).A -gt 16) {
        if ($x -lt $minX) { $minX = $x }
        if ($y -lt $minY) { $minY = $y }
        if ($x -gt $maxX) { $maxX = $x }
        if ($y -gt $maxY) { $maxY = $y }
      }
    }
  }
  if ($maxX -lt $minX -or $maxY -lt $minY) { return $false }
  $pad = 2
  $rx = [Math]::Max($x0, $minX - $pad)
  $ry = [Math]::Max($y0, $minY - $pad)
  $rw = [Math]::Min($x0 + $cw - $rx, $maxX - $rx + 1 + $pad)
  $rh = [Math]::Min($y0 + $ch - $ry, $maxY - $ry + 1 + $pad)
  $rect = New-Object System.Drawing.Rectangle($rx, $ry, $rw, $rh)
  $cropped = $src.Clone($rect, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
  $cropped.Save($destPath, [System.Drawing.Imaging.ImageFormat]::Png)
  $cropped.Dispose()
  return $true
}

$raw = [System.Drawing.Bitmap]::FromFile($InputPath)
$bmp = New-Object System.Drawing.Bitmap($raw.Width, $raw.Height, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.DrawImage($raw, 0, 0, $raw.Width, $raw.Height)
$g.Dispose()
$raw.Dispose()
$bmp = Remove-WhiteBorderBackground $bmp

if ($Mode -eq 'grid') {
  $names = $NamesCsv.Split(',')
  $cellW = [int]([Math]::Floor($bmp.Width / $Cols))
  $cellH = [int]([Math]::Floor($bmp.Height / $Rows))
  $i = 0
  for ($r = 0; $r -lt $Rows; $r++) {
    for ($c = 0; $c -lt $Cols; $c++) {
      if ($i -ge $names.Length) { break }
      $dest = Join-Path $OutputDir ($names[$i] + '.png')
      Crop-Tight $bmp ($c * $cellW) ($r * $cellH) $cellW $cellH $dest | Out-Null
      $i++
    }
  }
} elseif ($Mode -eq 'expressions_and_props') {
  $exprNames = @('laugh', 'blink', 'focus', 'dizzy', 'shy', 'sleepy')
  $propNames = @('laptop', 'banana', 'coffee', 'notebook', 'phone', 'dumbbell')
  $exprH = [int]([Math]::Floor($bmp.Height * 0.72))
  $rowH = [int]([Math]::Floor($exprH / 2))
  $colW = [int]([Math]::Floor($bmp.Width / 3))
  $i = 0
  for ($r = 0; $r -lt 2; $r++) {
    for ($c = 0; $c -lt 3; $c++) {
      $dest = Join-Path $OutputDir ($exprNames[$i] + '.png')
      Crop-Tight $bmp ($c * $colW) ($r * $rowH) $colW $rowH $dest | Out-Null
      $i++
    }
  }
  $propY = $exprH
  $propH = $bmp.Height - $propY
  $propW = [int]([Math]::Floor($bmp.Width / 6))
  for ($c = 0; $c -lt 6; $c++) {
    $dest = Join-Path $PropsDir ($propNames[$c] + '.png')
    Crop-Tight $bmp ($c * $propW) $propY $propW $propH $dest | Out-Null
  }
} elseif ($Mode -eq 'components') {
  $rowBands = @(
    @{ y0 = 0; y1 = [int]($bmp.Height * 0.37); cols = 3; names = @('head', 'ribbon', 'torso') },
    @{ y0 = [int]($bmp.Height * 0.37); y1 = [int]($bmp.Height * 0.69); cols = 4; names = @('arm_l', 'arm_r', 'leg_l', 'leg_r') },
    @{ y0 = [int]($bmp.Height * 0.69); y1 = $bmp.Height; cols = 2; names = @('tail', 'sack') }
  )
  foreach ($band in $rowBands) {
    $bandH = $band.y1 - $band.y0
    $bandW = [int]([Math]::Floor($bmp.Width / $band.cols))
    for ($c = 0; $c -lt $band.cols; $c++) {
      $dest = Join-Path $OutputDir ($band.names[$c] + '.png')
      Crop-Tight $bmp ($c * $bandW) $band.y0 $bandW $bandH $dest | Out-Null
    }
  }
}
$bmp.Dispose()
`

function buildMonkeyPetConfig() {
  return {
    schemaVersion: 2,
    id: "monkey_thief",
    name: "怪盗小猴子",
    description:
      "招牌怪盗小猴子，支持 60fps 贴图骨骼动画、自然眨眼、视线跟随与 24 套互动动作。",
    canvas: [240, 240],
    bones: [
      {
        id: "tail",
        src: "parts/tail.png",
        x: 132,
        y: 122,
        w: 86,
        h: 78,
        px: 142,
        py: 168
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
        showIn: ["steal"]
      },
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
        id: "arm_l",
        src: "parts/arm_l.png",
        x: 64,
        y: 114,
        w: 44,
        h: 66,
        px: 96,
        py: 126
      },
      {
        id: "torso",
        src: "parts/torso.png",
        x: 82,
        y: 110,
        w: 76,
        h: 74,
        px: 120,
        py: 146
      },
      {
        id: "arm_r",
        src: "parts/arm_r.png",
        x: 132,
        y: 112,
        w: 48,
        h: 64,
        px: 144,
        py: 126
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
      },
      {
        id: "prop",
        src: "",
        x: 148,
        y: 136,
        w: 54,
        h: 48,
        px: 174,
        py: 160,
        showIn: ["exercise", "drink_coffee"],
        slots: {
          dumbbell: "props/dumbbell.png",
          coffee: "props/coffee.png"
        }
      }
    ],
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
          head: { rot: { wave: "sin", freq: 1.6, amp: 2.2 } },
          ribbon: { rot: { wave: "sin", freq: 3.1, amp: 6, phase: -0.6 } },
          tail: { rot: { wave: "sin", freq: 2.6, amp: 11, phase: -0.9 } }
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
          root: { y: { wave: "absSin", freq: 5.2, amp: -4 } },
          head: { rot: { wave: "sin", freq: 5.2, amp: 6 } },
          arm_l: { rot: 12 },
          arm_r: { rot: { wave: "sin", freq: 11, amp: 20, base: -118 } },
          tail: { rot: { wave: "sin", freq: 6.4, amp: 18 } }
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
          root: {
            y: { wave: "absSin", freq: 5.6, amp: -4.5, base: 3 },
            rot: { wave: "sin", freq: 5.6, amp: 3, base: 9 }
          },
          leg_l: { rot: { wave: "sin", freq: 5.6, amp: 24 } },
          leg_r: { rot: { wave: "sin", freq: 5.6, amp: -24 } },
          arm_l: { rot: { wave: "sin", freq: 5.6, amp: -10, base: -16 } },
          arm_r: { rot: { wave: "sin", freq: 5.6, amp: 5, base: -46 } },
          sack: {
            rot: { wave: "sin", freq: 5.6, amp: 8, phase: -0.6, base: -6 }
          },
          head: { rot: { wave: "sin", freq: 2.8, amp: 5, base: -7 } },
          tail: { rot: { wave: "sin", freq: 5.6, amp: 15, phase: -1 } }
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
          head: { rot: -3 },
          arm_l: { rot: 8 },
          arm_r: { rot: { wave: "sin", freq: 2.4, amp: 2, base: -112 } },
          tail: { rot: { wave: "sin", freq: 2.8, amp: 8 } }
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
          root: {
            y: { wave: "absSin", freq: 7.2, amp: -5.5 },
            rot: { wave: "sin", freq: 7.2, amp: 3.5 }
          },
          leg_l: { rot: { wave: "sin", freq: 7.2, amp: 26 } },
          leg_r: { rot: { wave: "sin", freq: 7.2, amp: -26 } },
          arm_l: { rot: { wave: "sin", freq: 7.2, amp: -24 } },
          arm_r: { rot: { wave: "sin", freq: 7.2, amp: 24 } },
          head: { rot: { wave: "sin", freq: 7.2, amp: -3 } },
          ribbon: {
            rot: { wave: "sin", freq: 7.2, amp: 12, phase: -0.8, base: -10 }
          },
          tail: { rot: { wave: "sin", freq: 7.2, amp: 18, phase: -1.1 } }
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
          root: {
            y: { wave: "absSin", freq: 12.4, amp: -9 },
            rot: { wave: "sin", freq: 12.4, amp: 4.5, base: 8 }
          },
          leg_l: { rot: { wave: "sin", freq: 12.4, amp: 42 } },
          leg_r: { rot: { wave: "sin", freq: 12.4, amp: -42 } },
          arm_l: { rot: { wave: "sin", freq: 12.4, amp: -44 } },
          arm_r: { rot: { wave: "sin", freq: 12.4, amp: 44 } },
          head: { rot: { wave: "sin", freq: 12.4, amp: 3, base: -6 } },
          ribbon: {
            rot: { wave: "sin", freq: 12.4, amp: 16, phase: -0.7, base: -22 }
          },
          tail: {
            rot: { wave: "sin", freq: 12.4, amp: 24, phase: -1.1, base: -12 }
          }
        }
      },
      {
        id: "exercise",
        name: "锻炼",
        mode: "rig",
        poseSrc: "poses/exercise.png",
        slots: { head: "laugh", prop: "dumbbell" },
        particle: "sweat",
        weight: 8,
        duration: [3800, 5800],
        tracks: {
          root: { y: { wave: "halfSin", freq: 5.8, amp: -4 } },
          arm_l: { rot: { wave: "halfSin", freq: 5.8, amp: -68, base: -28 } },
          arm_r: { rot: { wave: "halfSin", freq: 5.8, amp: -68, base: -28 } },
          prop: { y: { wave: "halfSin", freq: 5.8, amp: -16 } },
          head: { rot: { wave: "sin", freq: 5.8, amp: 4 } },
          tail: { rot: { wave: "sin", freq: 5.8, amp: 16, phase: -0.8 } }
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
          arm_r: { rot: { wave: "sin", freq: 2.2, amp: 8, base: -36 } },
          head: { rot: { wave: "sin", freq: 2.2, amp: 3, base: 4 } },
          prop: { y: { wave: "sin", freq: 2.2, amp: 3 } }
        }
      },
      {
        id: "work",
        name: "工作",
        mode: "pose",
        poseSrc: "poses/work.png",
        weight: 9,
        duration: [4400, 6800],
        tracks: { root: { rot: { wave: "sin", freq: 2.1, amp: 1.8 } } }
      },
      {
        id: "work_laptop",
        name: "用电脑",
        mode: "pose",
        poseSrc: "poses/work_laptop.png",
        weight: 9,
        duration: [4600, 7000],
        tracks: { root: { rot: { wave: "sin", freq: 2.4, amp: 1.6 } } }
      },
      {
        id: "think",
        name: "思考",
        mode: "pose",
        poseSrc: "poses/think.png",
        particle: "question",
        weight: 10,
        duration: [3600, 5400],
        tracks: { root: { rot: { wave: "sin", freq: 1.8, amp: 2.2 } } }
      },
      {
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
        mode: "pose",
        poseSrc: "poses/jump.png",
        particle: "sparkle",
        weight: 7,
        duration: [2600, 3800],
        tracks: {
          root: {
            y: { wave: "absSin", freq: 6.4, amp: -18 },
            rot: { wave: "sin", freq: 6.4, amp: 5 }
          }
        }
      },
      {
        id: "celebrate",
        name: "庆祝",
        mode: "pose",
        poseSrc: "poses/celebrate.png",
        particle: "confetti",
        tracks: {
          root: {
            y: { wave: "absSin", freq: 7.8, amp: -14 },
            rot: { wave: "sin", freq: 7.8, amp: 7 }
          }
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
            y: { wave: "sin", freq: 1.4, amp: 1.6, base: 4 },
            scaleX: { wave: "sin", freq: 1.4, amp: 0.025, base: 1 },
            scaleY: { wave: "sin", freq: 1.4, amp: -0.022, base: 1 }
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
            y: { wave: "absSin", freq: 2.8, amp: -5 },
            rot: { wave: "sin", freq: 2.8, amp: 3 }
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
        tracks: { root: { rot: { wave: "sin", freq: 1.7, amp: 1.6 } } }
      },
      {
        id: "use_phone",
        name: "玩手机",
        mode: "pose",
        poseSrc: "poses/use_phone.png",
        weight: 11,
        duration: [4500, 7200],
        tracks: { root: { rot: { wave: "sin", freq: 2, amp: 1.8 } } }
      },
      {
        id: "eat_banana",
        name: "吃香蕉",
        mode: "pose",
        poseSrc: "poses/eat_banana.png",
        particle: "heart",
        weight: 10,
        duration: [4200, 6400],
        boostWhen: ["low_satiety"],
        tracks: { root: { y: { wave: "sin", freq: 7.2, amp: 2 } } }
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
            y: { wave: "absSin", freq: 6.2, amp: -5 },
            rot: { wave: "sin", freq: 3.1, amp: 6 }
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
            y: { wave: "sin", freq: 6.8, amp: 2.5, base: -4 },
            rot: { wave: "sin", freq: 6.8, amp: 6 }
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
            x: { wave: "sin", freq: 7.4, amp: 5 },
            rot: { wave: "sin", freq: 7.4, amp: 9 }
          }
        }
      },
      {
        id: "shy",
        name: "害羞",
        mode: "pose",
        poseSrc: "poses/shy.png",
        particle: "heart",
        tracks: { root: { rot: { wave: "sin", freq: 4.2, amp: 4.5 } } }
      },
      {
        id: "angry_pout",
        name: "气鼓鼓",
        mode: "pose",
        poseSrc: "poses/angry_pout.png",
        weight: 3,
        duration: [3200, 4600],
        boostWhen: ["low_mood"],
        tracks: { root: { y: { wave: "sin", freq: 8.5, amp: 0.9 } } }
      }
    ]
  }
}

function runSlice(inputPath, item) {
  const tmpScript = path.join(petDir, ".slice-tmp.ps1")
  fs.writeFileSync(tmpScript, psScript, "utf8")
  try {
    const args = [
      "-NoProfile",
      "-ExecutionPolicy",
      "Bypass",
      "-File",
      tmpScript,
      "-InputPath",
      inputPath,
      "-Mode",
      item.mode,
      "-OutputDir",
      item.mode === "expressions_and_props"
        ? path.join(petDir, "expressions")
        : path.join(petDir, item.outDir),
      "-NamesCsv",
      (item.names || []).join(","),
      "-Rows",
      String(item.rows || 0),
      "-Cols",
      String(item.cols || 0),
      "-PropsDir",
      path.join(petDir, "props")
    ]
    execFileSync("powershell", args, { stdio: "inherit" })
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
    fs.writeFileSync(
      path.join(petDir, "pet.json"),
      `${JSON.stringify(buildMonkeyPetConfig(), null, 2)}\n`,
      "utf8"
    )
    console.log(
      `已完成 ${processed} 张素材切图，并生成 src/assets/pets/monkey_thief/pet.json`
    )
  } else {
    console.log(
      "未在 src/assets/pets/monkey_thief/raw/ 找到原始素材，请先放入 parts.png、expressions.png、poses-1.png、poses-2.png、poses-3.png 后重新执行本脚本。"
    )
  }
}

main()
