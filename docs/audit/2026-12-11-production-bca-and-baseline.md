# 2026-12-11 BCA 页入仓与硬编码基线登记

## 事实

- 生产服务器 `/var/www/marguerite/bca.html`（44,644B，2026-12-09 部署）在 git 中**不存在**；
  本轮将其连同 `assets/bca/`（架构图、业务计划 PDF、缩略图）与 `assets/mallow/states-v3/`（状态视频集）
  取回本地 `website/`，使仓库与生产一致，并让站内链接门禁可覆盖该页。
- 该页含 24 个唯一硬编码字面量（22 处视频时长如 `3.5s`/`4.3s`/`2.5s`/`500ms`、若干参赛与演示链接、
  申请邮件正文中的 `marguerite.gxggm.com/bca.html` 域名片段）。这些是**内容数据**，不是设计令牌：
  每条视频的时长由素材本身决定，链接是参赛/演示的公开地址。
- `website/admin/admin-viz.css:179` 的 `180ms` 是 `var(--viz-t, 180ms)` 的兜底值（服务端版本已有，
  本地同步后首次进入扫描面）。

## 处置

- 按 `scripts/check-hardcoded-values.py` 的基线审计规则，逐条 `add` 登记并写 `change_log`；
  `baseline_cap` 等量上调 1160 → 1184（`raised_reason` 已记录）。
- 复查：`SUMMARY hits=1583 baseline=1583 new=0`。
- 同轮官网三件套门禁：链接 762 条 0 死链、发布面 229 文件全过审、硬事实对账全绿。

## 边界

- 本条只登记内容字面量；若后续把视频时长改为数据属性驱动（例如从 `<video>` 元数据读取），
  应在迁移完成后用 `--prune-stale` 回收这些条目，不得长期豁免。

## 2026-12-11 追加：BCA 页选择器修复引入的 2 个动画时长

- 背景：新版 BCA 页 47 个组件选择器全部写成 `.bca.X` 复合形式（HTML 中无 `bca` 类），实测命中 0、整张样式表失效；已按「`.bca.X` → `.bca .X`（两处三连选择器手工改为 `.bca .apply .card` / `.bca .hero__title .daisy`）」修复，并内联同款页脚雏菊（26 瓣 SVG + `footDaisyBloom` 动画，与 styles.css 同规则）。
- 该内联动画引入 2 个字面量：`1.15s`（动画时长）与 `55ms`（逐瓣延迟步长）。属品牌动效常量、与站内 `styles.css` 的 `footDaisyBloom` 完全一致，非设计债。
- 处置：按基线审计规则登记 2 条（`website/bca.html` / `1.15s`、`55ms`），`baseline_cap` 1184 → 1186，`raised_reason` 已记录；复查 `new=0`。
- 同轮硬事实：Rust 行数因设备 hello 身份修复与测试断言增加，由 557,109 → 557,155（832 文件不变），官网 field-notes 已同步，`check-website-claims` 复跑全绿。

## 2026-12-12 追加：BCA 页拆分后的基线对账

- 背景：2026-12-11 晚 `bca.html` 的内容被拆到 `website/bca/` 下的三个子页（`mallow-hotline.html`、`mallow-states.html`、`superbrain-extension.html`）。
  `bca.html` 不再含前两节登记的 8 个字面量（`1.15s`、`55ms`、`2.5s`、`3.5s`、`4.3s`、`500ms`、`20marguerite.gxggm.com`、
  `https://www.youtube-nocookie.com/embed/IJf_rg9p1DE`），门禁因此同时报 8 条「基线失效」与 35 行「新增命中」。
- 逐条核验（35 行命中按「文件 + 字面量」归并为 11 个唯一键）：
  - `website/bca/mallow-states.html`：`3.5s`、`4.3s`、`2.5s` 是「24 种状态」表格单元格里的视频时长文本，`500ms` 是接入规范正文里的交叉淡化说明，均非样式值；
  - `website/bca/mallow-hotline.html`：`https://youtu.be/IJf_rg9p1DE` 是演示视频外链，`https://github.com/KLJyouth1/mallow-hotline` 是项目包链接（页面已注明为计划地址）；
  - `website/bca/superbrain-extension.html`：`https://marguerite.gxggm.com` 是表格里展示的扩展站点权限；
  - 三个子页各自的 `gxggm.com`：Contact 行的联系邮箱域名；
  - `website/bca.html`：`mailto:` 正文含「由 marguerite.gxggm.com/bca.html 的申请入口生成」，URL 编码的中文被扫描器并入域名片段，属页面文案。
- 处置：11 个键按基线审计规则逐条 `add`。`bca.html` 的 8 个失效键移出基线，它们在前两节的 `add` 记录随键一并移除
  （审计按「相对 HEAD 的净差」对账，键已不存在时保留 `add` 记录会被判为不匹配）。`baseline_cap` 1186 → 1189，`raised_reason` 已记录。
- 复查：`SUMMARY hits=1589 baseline=1589 new=0`，退出码 0；`--self-test` 通过。
- 边界不变：这些条目是内容字面量；若后续改为数据驱动，迁移完成后仍应回收。

## 2026-12-14 追加：BCA 子页再拆分后 3 个外链首次进入扫描面

- 背景：`website/bca/mallow-hotline.html` 与 `website/bca/superbrain-extension.html` 的正文被再拆到二级子页
  （`website/bca/mallow-hotline/{demo,pitch,status,tech}.html`、`website/bca/superbrain-extension/{boundary,distribution,manifest,status}.html`），
  上一节登记的 3 个外链随之在**新路径**上再次命中（键按 `(file, line_pattern)` 匹配，父页条目仍有效、不失效）。
- 实测新增 3 键（`SCANNED=2259`）：

  | 文件 | 行 | 字面量 | 语义 |
  |---|---|---|---|
  | `website/bca/mallow-hotline/demo.html` | 46 | `https://youtu.be/IJf_rg9p1DE` | 「演示素材」表里草稿版演示视频的外链入口；页面声明不内嵌第三方播放器，只给链接 |
  | `website/bca/mallow-hotline/demo.html` | 47 | `https://github.com/KLJyouth1/mallow-hotline` | 「演示素材」表里公开代码库的入口；同页已注明「尚未上线（计划地址，上线后生效）」 |
  | `website/bca/superbrain-extension/manifest.html` | 48 | `https://marguerite.gxggm.com` | 「组成与版本」表里两版扩展的站点权限单元格（manifest 实测原文） |

- 逐条核验结论：三者都是**页面内容**（演示素材入口 / manifest 原文展示），不是端点、不是设计令牌、不是可令牌化的配置；
  与 2026-12-12 节对父页同名条目的判定完全一致。演示素材页与清单页的真实入口不得删除。
- 处置：3 键按基线审计规则逐条 `add`，`baseline_cap` 1187 → 1190，`raised_reason` 已追加。
- 边界不变：仍是内容字面量；若后续改为数据驱动，迁移完成后用 `--prune-stale` 回收。
