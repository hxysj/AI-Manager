# 怪盗小猴子（`monkey_thief_rive`）Rive 编辑器导入与状态机清单

本文档对应外部热加载模板 [pet.json](file:///D:/ai-manager-data/workspace/pets/monkey_thief_rive/pet.json)（`schemaVersion: 3`）。在 [rive.app](https://rive.app/) 按以下规范制作并导出 `character.riv` 放入 `D:\ai-manager-data\workspace\pets\monkey_thief_rive\character.riv`，然后在应用内 **设置 → 桌面管理 → 桌宠详情 → 刷新** 即可热加载生效。

## 1. 画板与状态机基础契约

| 配置项 | 精确名称 / 值 | 说明 |
| --- | --- | --- |
| Artboard（画板） | `PetMain` | 尺寸建议 `240 × 240`，透明背景 |
| State Machine | `PetFSM` | 应用通过 `stateMachineInputs("PetFSM")` 绑定输入 |
| 导出文件名 | `character.riv` | 单文件限制 ≤ `10 MB`，二进制头固定为 `RIVE` |
| 列表静态缩略图 | `preview.png` | 已预设为 `poses/idle.png` |

## 2. State Machine Inputs 契约（必须精确匹配）

| Input 名称 | 类型 | 取值范围 / 说明 | 应用侧驱动行为 |
| --- | --- | --- | --- |
| `actionCode` | Number | `0` ~ `23` | 对应下表 `actions[].code`，驱动主动作切换 |
| `isDragging` | Boolean | `true` / `false` | 拖拽浮窗期间置 `true` |
| `dragTilt` | Number | `-100` ~ `100`（`0` 为静止） | 由拖拽水平速度 `dragVelocity.x` 映射产生惯性摆动 |
| `lookX` | Number | `0` ~ `100`（`50` 为居中） | 鼠标水平视线跟随（`-1..1` → `0..100`） |
| `lookY` | Number | `0` ~ `100`（`50` 为居中） | 鼠标垂直视线跟随（`-1..1` → `0..100`） |
| `poke` | Trigger | 单次触发 | 点击桌宠触发 Q 弹挤压反馈 |
| `land` | Trigger | 单次触发 | 拖拽松手落地时触发缓冲回弹 |

## 3. 素材导入清单

目录位于 `src/assets/pets/monkey_thief/`：

### 3.1 骨骼拆解件（`parts/`，共 9 张）
`head.png`、`ribbon.png`、`torso.png`、`arm_l.png`、`arm_r.png`、`leg_l.png`、`leg_r.png`、`tail.png`、`sack.png`

### 3.2 替换表情头（`expressions/`，共 6 张）
`laugh.png`、`blink.png`、`focus.png`、`dizzy.png`、`shy.png`、`sleepy.png`

### 3.3 独立道具（`props/`，共 6 张）
`laptop.png`、`banana.png`、`coffee.png`、`notebook.png`、`phone.png`、`dumbbell.png`

### 3.4 参考/大透视全身姿态（`poses/`，共 24 套 + 偷看分层）
- 日常/潜行：`idle.png`、`walk.png`、`run.png`、`greeting.png`、`salute.png`、`steal.png`、`peek_wall.png` + `peek_actor.png`
- 办公/休闲：`think.png`、`work.png`、`work_laptop.png`、`read_book.png`、`use_phone.png`、`exercise.png`、`drink_coffee.png`、`eat_banana.png`、`listen_music.png`
- 情绪/互动：`jump.png`、`celebrate.png`、`sleep.png`、`wake_up.png`、`drag_hold.png`、`dizzy.png`、`shy.png`、`angry_pout.png`

> **防僵硬绑定建议**：将 `arm_l`、`arm_r`、`leg_l`、`leg_r`、`tail`、`ribbon` 设为 Mesh 并各绑 2~3 根子骨骼，弯曲时会呈软萌弧线；`tail` 和 `ribbon` 可加随 `dragTilt` 联动的滞后摆动。

## 4. 推荐分层状态机（4 Layers）

1. **Base Motion**：按 `actionCode == <code>` 切换 24 个主动作；Transition 设 `Duration: 200~300ms` 自动 Crossfade 融合。
2. **Blink**：独立眨眼层，每 3~5 秒自动切换 `expressions/blink.png`（睡觉/眩晕/听音乐态可静音该层）。
3. **LookAt 2D Blend**：用 `lookX`、`lookY` 驱动 1D/2D Blend State，微调头部与眼神朝向。
4. **Physics / Reaction**：用 `poke` / `land` Trigger 叠加挤压弹性动画，用 `dragTilt` 驱动拖拽惯性甩尾与身体倾斜。

## 5. `actionCode` 完整映射表（0 ~ 23）

| code | action id | 中文名 | 对应素材 | 触发/权重说明 |
| ---: | --- | --- | --- | --- |
| `0` | `idle` | 待机 | `poses/idle.png` | 默认待机 (`triggers.idle`) |
| `1` | `walk` | 走路 | `poses/walk.png` | weight `12`, `[3600, 5600]`ms |
| `2` | `run` | 跑步 | `poses/run.png` | weight `7`, `[3000, 4600]`ms |
| `3` | `greeting` | 打招呼 | `poses/greeting.png` | weight `10`, `[3200, 4800]`ms |
| `4` | `salute` | 敬礼 | `poses/salute.png` | weight `8` / `triggers.hover` |
| `5` | `steal` | 偷香蕉 | `poses/steal.png` | weight `11`, `[3600, 5600]`ms |
| `6` | `peek` | 偷看 | `poses/peek_wall.png` + `peek_actor.png` | `triggers.edge_peek`（墙面固定不动） |
| `7` | `think` | 思考 | `poses/think.png` | weight `10` / `triggers.ai_think`, `ai_reply` |
| `8` | `work` | 工作 | `poses/work.png` | weight `9`, `[4400, 6800]`ms |
| `9` | `work_laptop` | 用电脑 | `poses/work_laptop.png` | weight `9` / `triggers.ai_work` |
| `10` | `read_book` | 看书 | `poses/read_book.png` | weight `11`, `[4800, 7600]`ms |
| `11` | `use_phone` | 玩手机 | `poses/use_phone.png` | weight `11`, `[4500, 7200]`ms |
| `12` | `exercise` | 锻炼 | `poses/exercise.png` | weight `8`, `[3800, 5800]`ms |
| `13` | `drink_coffee` | 喝咖啡 | `poses/drink_coffee.png` | weight `9`, `[4200, 6400]`ms |
| `14` | `eat_banana` | 吃香蕉 | `poses/eat_banana.png` | weight `10` / `triggers.care_feed` / `low_satiety` |
| `15` | `listen_music` | 听音乐 | `poses/listen_music.png` | weight `10`, `[4600, 7200]`ms |
| `16` | `jump` | 开心 | `poses/jump.png` | weight `7` / `triggers.care_play` |
| `17` | `celebrate` | 庆祝 | `poses/celebrate.png` | `triggers.poke_combo`, `ai_done` |
| `18` | `sleep` | 睡觉 | `poses/sleep.png` | weight `5` / `triggers.care_rest` / `low_energy`, `late_night` → `wake_up` |
| `19` | `wake_up` | 醒来 | `poses/wake_up.png` | `[2600, 3400]`ms |
| `20` | `drag_hold` | 被拎起 | `poses/drag_hold.png` | `triggers.drag` |
| `21` | `dizzy` | 晕头转向 | `poses/dizzy.png` | `triggers.shake_dizzy` |
| `22` | `shy` | 害羞 | `poses/shy.png` | `triggers.care_pet` |
| `23` | `angry_pout` | 气鼓鼓 | `poses/angry_pout.png` | weight `3` / `low_mood` |

## 6. 导出与热加载验证清单

- [ ] 画板名为 `PetMain`、状态机名为 `PetFSM`、7 个 Input 名称与类型完全一致
- [ ] `character.riv` 体积 ≤ `10 MB`，文件放入 `D:\ai-manager-data\workspace\pets\monkey_thief_rive\`
- [ ] 打开应用 → **设置 → 桌面管理 → 桌宠详情** → 点击左侧 **「刷新」**
- [ ] 验证：列表显示静态 `preview.png`、悬停动作卡片切换对应 `actionCode`、鼠标移动驱动 `lookX/lookY`、点击触发 `poke`、拖拽倾斜与松手 `land` 回弹
