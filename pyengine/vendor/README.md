# vendored 依赖

给制片台后端用的**仓外量具**目录。**许可状态未确认，因此默认不启用**（见下）。

## ⚠️ 许可与来源风险（2026-12-03 复核，工单 #38 · T4b）

- 本目录**没有 LICENSE 文件、没有 SPDX 头、没有任何许可声明**；唯一的来源记录是
  本 README 的一句自述（「作者本地项目 `temp_20261115_03/review-kit` 的逐字副本」），
  在仓库内**不可核验**（无上游 URL、无提交历史、无版本号标签文件）。
- 因此这份副本**不能**被当作「随仓库正常发布的依赖」：网关代码不把仓内路径绑成默认值，
  `pyengine/src/opensquilla/gateway/studio.py` 的 `review_kit_paths()` 默认只解析
  **配置指定的外部量具**。要用仓内副本必须显式开关：
  `MARGUERITE_REVIEW_KIT_USE_VENDORED=1` 或 `provider.json` 的 `useVendoredReviewKit: true`。
- 量具缺席时的行为是**诚实降级**，不是假通过：`_review_kit_status()` 返回
  `available: false` + 已搜索路径 + 许可说明；审片把缺读数的项标 `UNVERIFIED`。
- 发布前需要做的事（未完成，勿当作已解决）：确认作者本机那份项目的授权范围，
  补齐 `LICENSE` + 来源与版本记录，或把本目录移出仓库、只保留外部路径配置。

## 内容

- `review-kit/review_kit.py` — 生成式视频审片量具（ffprobe 实测 + 抽帧 + 刚性背景位移 +
  崩坏检查 + 逐条对账），`KIT_VERSION = review-kit/1.0`。
- `review-kit/spec_tool.py` — `marguerite.production.spec/v1` 的校验/补全/渲染。
  工作台 schema 已改为「`MARGUERITE_WORKBENCH_SCHEMA` → 相对本文件推导到仓库
  `docs/design/`」，不再写死任何人的本机绝对路径。
- `review-kit/models/` — MediaPipe `.task` 权重不入库（12 MB 二进制），缺文件时量具
  自动降级并在报告里标 UNVERIFIED，详见该目录 README。

## 解析顺序（见 `studio.py` 的 `review_kit_paths()` / `review_model_dir()`）

1. 环境变量 `MARGUERITE_REVIEW_KIT` / `MARGUERITE_REVIEW_KIT_MODELS`
2. `~/.marguerite/studio/provider.json` 的 `reviewKitDir` / `reviewModelDir`
3. `MARGUERITE_REVIEW_KIT_SEARCH`（`os.pathsep` 分隔的额外搜索目录）
4. 仓库内 `pyengine/vendor/review-kit/` —— **仅当显式启用**（许可未确认，见上）

这里的文件是外部项目的逐字副本，不随本仓库的引擎版本演进；除上面那处**必须**的本机路径
修正外，改动请先回上游，再整体替换，别在副本里打补丁。

依赖（量具自己的，不是网关的）：`numpy`、`opencv-python`、`ffprobe/ffmpeg`，可选
`mediapipe`；`spec_tool.py` 另需 `jsonschema`。解释器用
`MARGUERITE_REVIEW_PYTHON` / `provider.json.reviewPython` 指定。
