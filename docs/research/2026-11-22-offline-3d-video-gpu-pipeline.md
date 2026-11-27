# 离线 3D / 视频 GPU 管线研究（2026-11-22）

> 状态：**研究文档，不是已交付的生成能力。** 当前机器没有可用 GPU、没有
> `ARK_API_KEY`、没有 Blender 可执行文件；因此本文只回答「有 GPU 后怎么接」，
> 不承诺「批量生成 30 集 / 1:1 数字人」。

## 1. 当前基线（已存在，可复现）

| 能力 | 现状 | 证据 |
| --- | --- | --- |
| 风格化 3D 胸像 | 纯 Python/trimesh 程序化构建，37 网格、约 3.8 万三角面 | `deliverables/media-1116/3d/marguerite_bust_stylized.glb`、`build_stylized_bust.py` |
| 逐帧 3D 渲染 | Three.js + Playwright 确定性渲染 576 帧，ffmpeg 编码 1080p/24fps/24s | `artifacts/drama-3d-teaser.html`、`deliverables/media-1116/drama/第七夜的灯_3D动态先导片_24s.mp4` |
| 动作规格 | OpenMotion JSON 动作层，已有 skill/adapter | `skills/openmotion-director/`、`docs/openmotion-adapter.md` |
| 图像/视频生成 API | **不可用**：`ARK_API_KEY` 缺失 | 先导片 README 已明确标注 |

基线结论：**几何 + 相机 + 灯光 + 编码**这条 CPU 管线是通的；缺的是
「参考图 → 高保真网格」和「静帧/首尾帧 → 视频」两段生成能力。

## 2. 候选开源项目（只选可离线部署的）

| 项目 | 角色 | 适合阶段 | 关键风险 |
| --- | --- | --- | --- |
| [Tencent-Hunyuan/Hunyuan3D-2.1](https://github.com/Tencent-Hunyuan/Hunyuan3D-2.1) | 单图/多图 → 带 PBR 的 3D 网格 | 角色/道具资产生成 | 权重与显存门槛高；许可证需逐项核对；生成拓扑不适合直接绑定 |
| [microsoft/TRELLIS](https://github.com/microsoft/TRELLIS) | 单图 → 3D 资产（结构化潜变量） | 快速概念资产 | 官方示例偏大显存；输出需重拓扑 |
| [VAST-AI-Research/TripoSR](https://github.com/VAST-AI-Research/TripoSR) | 单图 → 快速粗模 | 低门槛 PoC / 预热 | 细节与背面质量有限；不适合特写 |
| [Wan-Video/Wan2.2](https://github.com/Wan-Video/Wan2.2) | 文生视频 / 图生视频（TI2V-5B、A14B） | 镜头延展、氛围镜头 | 官方 5B 的「24GB 消费卡」是宣传口径，必须实测；长镜头要分段拼接 |
| [comfyanonymous/ComfyUI](https://github.com/comfyanonymous/ComfyUI) | 节点式编排 + HTTP API | 把 3D/视频模型串成可重放工作流 | 不是模型；自定义节点质量参差，需锁版本 |
| [threestudio-project/threestudio](https://github.com/threestudio-project/threestudio) | 文/图 → 3D 的 SDS 框架 | 研究型资产 | 慢、显存高、结果不稳定，不建议进生产 |

许可证提醒：Hunyuan3D、TRELLIS、Wan2.2 的**代码许可证与权重许可证可能不同**，
商用前必须逐项读 `LICENSE`/模型卡；本文不给出商用结论。

## 3. 推荐管线（按闸门推进，不一次上全量）

```text
参考图/设定
  → [G1] 单图转 3D（TripoSR 粗模 或 Hunyuan3D-2.1 精模）
  → 清理/重拓扑/UV/烘焙（Blender 或 trimesh + 外部 DCC）
  → 绑定与动作（OpenMotion 规格 → 骨骼/程序化动画）
  → [G2] 逐帧渲染（Three.js/Blender，确定性 seed + 帧号）
  → [G3] 视频生成补镜头（Wan2.2 I2V，仅用于实拍难以完成的镜头）
  → 剪辑/混音/字幕（ffmpeg）
```

### G1：单张参考图 → 网格（先 1 个镜头，不做批量）

- 输入：一张正脸/半身参考图，分辨率 ≥ 1024，背景干净；
- 输出：`.glb` + 预览图 + 网格报告（面数、包围盒、材质数）；
- 通过条件：
  - 正面轮廓与参考图误差可被人工接受；
  - 无背景平面、无悬浮发丝、无穿模；
  - 面数 ≤ 15 万（进引擎前），有 UV；
- 失败处理：退回程序化胸像（当前基线），不把粗模当最终交付。

### G2：确定性渲染（当前已具备，扩展到批量）

- 每帧由 `t = frame / fps` 驱动，禁止 `Math.random()` 无种子；
- 渲染清单：`shot_id, seed, camera_path, lighting, frame_range, fps, resolution`；
- 产物：PNG 序列 + `render-manifest.json` + 校验和；
- 通过条件：同一清单重复渲染，SSIM ≥ 0.995；缺帧率为 0。

### G3：视频生成（有 GPU 才启用）

- 只做「镜头补全」：首帧/尾帧来自 G2 的确定性渲染，Wan2.2 I2V 生成中间帧；
- 单镜头 ≤ 5s，分段生成后用 ffmpeg 拼接；不做 30 集一次性排队；
- 通过条件：人脸/服装一致性人工抽检通过；闪烁率低于阈值；无版权/安全违规；
- 若显存不足：降到 480p/16fps 做预演，不冒充 1080p 成片。

## 4. 硬件与时间门槛（待实测，不是承诺）

| 阶段 | 最低建议 | 说明 |
| --- | --- | --- |
| TripoSR 粗模 | 8–12GB VRAM | 单图、低分辨率，分钟级 |
| Hunyuan3D-2.1 / TRELLIS | 24GB 起，48GB 更稳 | 官方示例含多视图/高分辨率，实际峰值需 `nvidia-smi` 记录 |
| Wan2.2 TI2V-5B | 24GB 起（官方宣传口径） | 5s/720p 的生成时间与峰值显存必须本机实测 |
| Wan2.2 A14B | 80GB 级 / 多卡 | 不适合单卡桌面批量 |
| 批量 30 集 | **当前不具备** | 缺 GPU、缺模型权重、缺存储与审核流程 |

必须记录的指标：峰值 VRAM、单镜头耗时、失败重试率、每集成本、人工返工时长。
没有这些数字，不允许对外写「批量生成已就绪」。

## 5. 与现有代码的接线点（不新增页面）

| 现有模块 | 接法 |
| --- | --- |
| `core/src/tools/video_gen.rs` | 已有生成工具边界；GPU 管线作为本地 provider 接入，不新增 UI |
| `skills/openmotion-director/` | 继续产出动作 JSON；3D 管线消费同一 schema |
| `artifacts/render-glb.html` / `drama-3d-teaser.html` | 作为确定性渲染器，新增 `render-manifest` 输入即可 |
| `deliverables/media-1116/3d/` | 资产与报告目录；不把研究文档混进交付物 |
| `core/src/kb` / RAGFlow | 本期不接；3D 资产检索不是当前瓶颈 |

## 6. 明确不承诺

1. 没有 GPU 前，**不承诺**批量生成 30 集、批量角色、批量 3D 资产；
2. 没有生成 API/本地权重前，**不承诺**「参考图 1:1 数字人」；
3. 没有 Blender/绑定管线前，**不承诺**全身骨骼动画与口型同步；
4. 不用 ffmpeg 把静帧平移/缩放伪装成「AI 视频」；
5. 不把 TripoSR 粗模或程序化胸像写成「照片级重建」。

## 7. 下一步（有 GPU 后按顺序）

1. 在 WSL2/CUDA 环境跑 TripoSR 单图，记录峰值 VRAM 与耗时；
2. 同一张参考图跑 Hunyuan3D-2.1，比较轮廓/材质/拓扑；
3. 用现有 Three.js 渲染器出 5s 镜头，接 Wan2.2 TI2V-5B 做首帧延展；
4. 只有单镜头指标稳定后，才讨论 5 镜头/单集；30 集批量必须另立预算与审核；
5. 所有产物写 `render-manifest.json` + 校验和，保证可重放。

## 参考

- Hunyuan3D-2.1: <https://github.com/Tencent-Hunyuan/Hunyuan3D-2.1>
- TRELLIS: <https://github.com/microsoft/TRELLIS>
- TripoSR: <https://github.com/VAST-AI-Research/TripoSR>
- Wan2.2: <https://github.com/Wan-Video/Wan2.2>
- ComfyUI: <https://github.com/comfyanonymous/ComfyUI>
- threestudio: <https://github.com/threestudio-project/threestudio>
- 现有 3D 交付边界：`deliverables/media-1116/3d/README-v2.md`
- 现有先导片边界：`deliverables/media-1116/drama/README-3D动态先导片.md`
