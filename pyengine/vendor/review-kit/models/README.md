# review-kit 量具模型目录

`review_kit.py` 的人脸/手部关键点用 MediaPipe Tasks 的 `.task` 权重（**不入库**，
12 MB 二进制且可公开下载）。缺文件时量具**自动降级**（Haar 级联 / 标注 UNVERIFIED），
不会把「没跑检测」说成「检测通过」。

需要完整读数时放这两个文件：

| 文件 | 来源 |
|---|---|
| `face_landmarker.task` | https://storage.googleapis.com/mediapipe-models/face_landmarker/face_landmarker/float16/1/face_landmarker.task |
| `hand_landmarker.task` | https://storage.googleapis.com/mediapipe-models/hand_landmarker/hand_landmarker/float16/1/hand_landmarker.task |

解析顺序（见 `opensquilla/gateway/studio.py` 的 `review_kit_paths()` /
`review_model_dir()`）：

1. 环境变量 `MARGUERITE_REVIEW_KIT` / `MARGUERITE_REVIEW_KIT_MODELS`
2. `~/.marguerite/studio/provider.json` 的 `reviewKitDir` / `reviewModelDir`
3. 仓库内 `pyengine/vendor/review-kit/`（默认，随仓库发布）
