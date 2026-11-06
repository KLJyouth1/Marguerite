# 外部工具适配器（DetectorScope / Code2Video）

> 本文件记录 2026-11-02 接入的两个外部工具：**默认关闭**、独立 venv、可单独回退。
> 不新增本项目依赖，不执行任何来源不明的下载脚本；安装只走官方包管理器（pip / 官方 PyPI 包）。
> 本机直连 `pypi.org` 超时，安装经清华 PyPI 镜像完成，并核对了 wheel 的 sha256。

## 0. 一行许可结论

| 工具 | 上游与版本（获取日期 2026-11-02） | 许可证 | 一行结论 |
|---|---|---|---|
| DetectorScope | <https://github.com/google-deepmind/detectorscope>（HEAD `52ecc87`）· PyPI `detectorscope` **0.0.1**（wheel sha256 `bcdbe9375b89b5a28cebcafd1c1778cb2e6c54638a9d1bb47162d0771239b226`） | 代码 **Apache-2.0**（`Copyright 2026 Google LLC`）；模型与素材 **CC-BY-4.0**；底层 Gemma-2 权重另受 **Gemma Terms of Use** 约束 | 许可清晰、允许商用；本仓只经 pip 装入独立 venv、**不再分发权重**，故无同许可证传染；权重在运行时由上游 HuggingFace 仓库下载。 |
| Code2Video | <https://github.com/showlab/Code2Video>（HEAD `1142d8e`，2026-08-24）· 论文 <https://arxiv.org/abs/2510.01174> | **MIT**（仓库根 `LICENSE`，`Copyright (c) 2025 Anno Yanzhe Chen`） | MIT 许可清晰，可自托管与再分发；本仓**不复制上游源码**，只实现同思路的确定性「文档/代码 → Manim → mp4」生成器，也不使用其数据集。 |

## 1. 代码位置与开关

| 项 | 位置 |
|---|---|
| DetectorScope 适配器 | `core/src/tools/detectorscope.rs`（工具名 `detectorscope`） |
| Code2Video 适配器 | `core/src/tools/code2video.rs`（工具名 `code2video`） |
| 注册（默认不编译进工具面） | `core/src/tools/builtin.rs`，`#[cfg(feature = "external-detectorscope")]` / `#[cfg(feature = "external-code2video")]` |
| Cargo feature | `core/Cargo.toml`：`external-detectorscope = []`、`external-code2video = []`（默认不启用） |

启用（二选一，可单独启用）：

```bash
cargo build -p marguerite-core --features external-detectorscope
cargo build -p marguerite-core --features external-code2video
```

回退：不启用对应 feature 即可（工具不进注册表）；彻底移除时删除对应模块文件与注册 4 行即可，不触碰其它模块。

## 2. 独立运行环境（不污染项目依赖）

| 工具 | venv 位置 | 实际安装版本 | 安装命令（官方 pip + PyPI 镜像） |
|---|---|---|---|
| DetectorScope | `%LOCALAPPDATA%\Marguerite\python\detectorscope` | detectorscope 0.0.1 + torch / transformers | `python -m venv <dir>` 后 `pip install -i https://pypi.tuna.tsinghua.edu.cn/simple detectorscope` |
| Code2Video | `%LOCALAPPDATA%\Marguerite\python\code2video` | manim 0.22.1（Python 3.12.13） | `python -m venv <dir>` 后 `pip install -i https://pypi.tuna.tsinghua.edu.cn/simple manim` |

解释器发现顺序：显式参数 → `MARGUERITE_DETECTORSCOPE_PYTHON` / `MARGUERITE_CODE2VIDEO_PYTHON` →
托管 venv → `MARGUERITE_PYTHON` → PATH。全部只接受真实存在的文件。

## 3. 实测状态（2026-11-02）

- **DetectorScope：只能接口，推理未跑通。** 包已安装且 `import detectorscope` 成功，桥脚本真实运行；
  加载权重时返回 `MODEL_UNAVAILABLE`（本次真实 e2e 用时 117.66 秒后失败）。卡点：
  `huggingface.co` 在本机 DNS 不可解析（`[Errno 11001] getaddrinfo failed`），
  且本机无 `liamdugan/detector-scope` 缓存。适配器不会改用非官方镜像或来源不明脚本下载权重。
- **Code2Video：能真跑。** `manim 0.22.1` 可 import；最小样例
  （`Text` + `Write` 1.3 秒、`-ql 480p15`）真实渲染 exit 0，**耗时 11.698 秒**；
  完整适配器 e2e（文档类，经 Rust 工具链路）**耗时 23.853 秒**，mp4 `ftyp` 校验通过；
  代码类场景单独冒烟 **20.584 秒**，产出 23,987 字节 mp4。
  本机 `ffmpeg 8.1.1` 可用；Python 3.14 不适合（Manim 轮子不全），已用 3.12。

## 4. 已知边界

- DetectorScope 上游自述为研究产物，会误判真人文本；**禁止**用于学术诚信、招聘等对个人不利的决策。
- 两适配器都不做静默截断：超长输入、超页数、非结构化输出、超时、缺依赖都返回稳定错误码与可读原因。
- Code2Video 只做确定性场景（不调用 LLM、无旁白/配乐），CJK 依赖系统字体（Windows 默认 Microsoft YaHei）。

## 5. 验证证据（2026-11-02）

主工作区（`d:\Downloads\Marguerite`，fresh run）：

| 命令 | 结果 |
|---|---|
| `cargo check -p marguerite-core --lib --features external-detectorscope,external-code2video` | exit 0 |
| `cargo test -p marguerite-core --lib tools::detectorscope::tests` | **14 passed; 0 failed; 1 ignored** |
| `cargo test -p marguerite-core --lib tools::code2video::tests` | **14 passed; 0 failed; 1 ignored** |
| `cargo test ... tools::code2video::tests::real_code2video_end_to_end -- --ignored` | **1 passed**；`elapsedMs=23853`，mp4 合法 |

隔离副本（`E:\mq-verify` = HEAD + 本次改动，用于在并发会话改坏共享工作区时取得独立证据）：

| 命令 | 结果 |
|---|---|
| `cargo clippy -p marguerite-core --lib --features external-detectorscope,external-code2video -- -D warnings` | exit 0 |
| `cargo clippy -p marguerite-core --lib --tests --features ... -- -D warnings -A clippy::unnecessary-cast` | exit 0 |
| `cargo test ... tools::detectorscope::tests::real_detectorscope_end_to_end -- --ignored` | 预期失败：`MODEL_UNAVAILABLE`（HuggingFace DNS 不可达），**不是代码缺陷** |

> 说明：`-A clippy::unnecessary-cast` 只用于抑制 HEAD 既有的
> `core/src/tools/computer_use.rs:1533` 测试断言里的同型转换告警，与本次改动无关。
> 仓库级 `bash scripts/verify.sh --clean --all` **本轮未运行**：工作区同时有多个会话在改
> `plan/`、`context/`、`memory/`、`codeintel/` 等模块，中间态会随机把门禁染红；
> 本次以「主工作区定向测试 + 隔离副本 clippy」两套独立证据为准。
