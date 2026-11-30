# Mallow 桌宠化 — 本批说明（staged，未推送）

> Noah 已决定做（2026-11-29 21:08 两小时期限）。只写 staged 文件，
> **绝不推送、不改仓库、不创建账号、不发真实请求、不写真实密钥**。
> 娃娃本体 0 行新画，全部复用桥上已有的 `DollCompanion.vue`。

## 文件（本目录即交付物）

| 文件 | 说明 |
|---|---|
| `mallow-pet-design-2026-11-30.md` | 设计稿：定位、窗口行为、状态映射、交互、性能/可达性、Tauri 侧、接线步骤、诚实边界、待 Noah 定夺 |
| `webui/src/composables/useMallowPet.ts` | 状态机：只认 7 种真实 Agent 事件、done/celebrating dwell、error 粘性、勿扰丢弃、拖拽数学、偏好读写（键 `marguerite.mallow-pet.prefs.v1`） |
| `webui/src/components/marguerite/MallowPetWindow.vue` | 窗口外壳：复用 DollCompanion（120px）、单击开聊天、右键菜单（换装/勿扰/隐藏）、原生拖拽优先 + JS 兜底 |
| `webui/src/composables/useMallowPet.test.ts` | vitest 24 个 |
| `webui/src/components/marguerite/MallowPetWindow.test.ts` | vitest 13 个 |
| `gui/src-tauri/src/mallow_pet.rs` | 4 个 Tauri 命令（show/hide/toggle/open_chat，async 建窗）+ 3 个 Rust 单测（**未编译**） |
| `gui/src-tauri/tauri.conf.json.pet-window-snippet.json` | 窗口配置片段（168×208，无框透明置顶，不进任务栏） |
| `gui/src-tauri/capabilities/mallow-pet-capability-snippet.md` | allowlist 补法（三处同步：lib.rs + build.rs + capabilities） |
| `gui/src-tauri/lib-rs-integration-snippet.txt` | lib.rs 合入步骤 |
| `CLOSED-LOOP.md` | 闭环检查（10 条链路） |
| `README.md` | 本文件 |

## 关键决定（与复盘的关系）

- REVIEW.md 决定 9 原写“桌宠化不做”；Noah 21:08 已推翻，本批以
  Noah 最新决定为准。
- 桥上已有另一套桌宠 `pet-overlay`（鲸鱼娘，360×420，batch-9 lib.rs）：
  Mallow 是第二扇独立窗口（label `mallow-pet`，168×208），命令、权限、
  存储键全部另起前缀，**不碰 pet-overlay**；鲸鱼娘去留待 Noah 定夺，
  默认共存。

## 实跑结果（独立 harness，`review/harness`）

- vitest 本批：**37/37 通过**（24 + 13），两遍一致。
- vitest 全量：**164/164 通过**（12 个文件），无回归。
- vue-tsc：**0 报错**。
- tauri.conf 片段：JSON 解析通过。
- Rust：未编译（本机无 cargo / rustfmt，只做了人工核对）。

复跑方法（harness 镜像与本目录文件逐字节一致，已 `diff` 核对）：

```bash
cd ~/workspace/marguerite-push-2026-11-30/review/harness
TZ=Asia/Shanghai npx vitest run --config vitest.config.ts useMallowPet MallowPetWindow
npx vue-tsc --noEmit -p tsconfig.check.json
```

harness 镜像位置（与本批同内容，供测试用，不作为交付物）：
`review/webui/src/composables/useMallowPet{.ts,.test.ts}`、
`review/webui/src/components/marguerite/MallowPetWindow{.vue,.test.ts}`。

## 待办（不在本批做，见 CLOSED-LOOP.md）

- 待接线：真实事件流（主窗口 → pet 窗口）、`/mallow-pet` 路由、
  托盘“显示 Mallow”入口。
- 待 Windows：`cargo check` / `cargo test mallow_pet`、真机建窗、
  原生拖拽/置顶/透明验证、release 下 ACL 反向验证。
- 待 Noah：鲸鱼娘去留、桌宠默认开/关、尺寸、勿扰默认。
