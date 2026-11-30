"""GELab-Zero 模型配置（Workbench 后端）。

配置即版本：``CONFIG_VERSION`` 与每一次配置变更一起记日志，变更可追溯。
读取发生在调用时（不是 import 时），与 workbench ``config.py`` 的约定一致，
测试可在构造前改环境变量。

已核实事实（照此实现，不许改数字）：
- 模型 GELab-Zero-4B-preview（预览版），HF ``stepfun-ai/GELab-Zero-4B-preview``，
  约 8.9 GB safetensors（int8 约 4.4 GB、int4 约 2.2 GB），
  基底 Qwen3-VL-4B-Instruct，上下文 262,144 tokens
  （第三方数据，标注未在官方卡面亲见）。
- 许可混用：代码 MIT、权重 Apache 2.0、依赖的 YADB 是 LGPL v3——
  集成时须法务复核 YADB 的使用方式，不可当作 MIT/Apache 无条件使用。
- 部署形态是“电脑 host + 手机被控”；仓库无 Android 客户端 / APK。

本模块不存任何密钥、不读任何密钥文件。Ollama / vLLM endpoint 只记地址，
不记 token；若将来某 provider 需要鉴权，token 走环境变量注入、绝不落盘。
"""

from __future__ import annotations

import logging
import os
from dataclasses import dataclass, field

logger = logging.getLogger(__name__)

# 配置即版本：改默认值、改字段含义、改环境变量名，都必须同步 bump 本版本号，
# 并在变更日志里留一行（谁改的、为什么改、旧值如何迁移）。
CONFIG_VERSION = "1.0.0"

# 模型标识（已核实，不许改数字/改名）。
MODEL_ID = "stepfun-ai/GELab-Zero-4B-preview"
MODEL_DISPLAY_NAME = "GELab-Zero-4B-preview"
MODEL_BASE = "Qwen3-VL-4B-Instruct"
MODEL_CONTEXT_TOKENS = 262_144  # 第三方数据，标注未在官方卡面亲见
MODEL_SIZE_GB_FP = 8.9
MODEL_SIZE_GB_INT8 = 4.4
MODEL_SIZE_GB_INT4 = 2.2

# 许可（已核实）：代码 MIT、权重 Apache 2.0、YADB LGPL v3（须法务复核）。
LICENSE_CODE = "MIT"
LICENSE_WEIGHTS = "Apache-2.0"
LICENSE_YADB = "LGPL-3.0-only"  # 依赖的 YADB：法务复核前不可当作 MIT/Apache 使用

ENV_ENABLED = "MARGUERITE_GELAB_ENABLED"
ENV_PROVIDER = "MARGUERITE_GELAB_PROVIDER"
ENV_ENDPOINT = "MARGUERITE_GELAB_ENDPOINT"
ENV_MODEL = "MARGUERITE_GELAB_MODEL"
ENV_DEVICE = "MARGUERITE_GELAB_DEVICE"
ENV_MCP_URL = "MARGUERITE_GELAB_MCP_URL"

DEFAULT_ENDPOINT_OLLAMA = "http://localhost:11434"
DEFAULT_ENDPOINT_VLLM = "http://localhost:8000"

PROVIDERS = ("ollama", "vllm")
DEVICES = ("auto", "cpu", "cuda", "mps")


@dataclass(frozen=True)
class GelabConfig:
    """GELab-Zero 运行配置。默认未启用：没配好之前一切返回未接通。"""

    enabled: bool = False
    provider: str = "ollama"  # ollama | vllm
    endpoint: str = DEFAULT_ENDPOINT_OLLAMA
    model: str = MODEL_ID
    device: str = "auto"  # auto | cpu | cuda | mps
    mcp_url: str = ""  # GUI-MCP Server 地址（2025-12-12 上线）；空 = 未接通
    config_version: str = CONFIG_VERSION

    def validate(self) -> list[str]:
        """返回问题清单；空清单 = 配置自洽（自洽 ≠ 服务可用，见 service.probe）。"""
        problems: list[str] = []
        if self.provider not in PROVIDERS:
            problems.append(f"未知 provider：{self.provider}（可选 ollama / vllm）")
        if self.device not in DEVICES:
            problems.append(f"未知设备选择：{self.device}（可选 auto / cpu / cuda / mps）")
        if self.enabled and not self.endpoint.strip():
            problems.append("已启用但 endpoint 为空")
        if self.enabled and self.provider == "ollama" and not self.endpoint.startswith("http"):
            problems.append(f"Ollama endpoint 须是 http(s) 地址：{self.endpoint}")
        if self.enabled and self.model != MODEL_ID:
            problems.append(
                f"模型名不是已核实的预览版标识：{self.model}（应为 {MODEL_ID}）")
        return problems


def load_config() -> GelabConfig:
    """从环境变量读配置（调用时读取）。变更记日志：配置即版本。"""
    provider = os.environ.get(ENV_PROVIDER, "ollama").strip().lower() or "ollama"
    endpoint = os.environ.get(ENV_ENDPOINT, "").strip()
    if not endpoint:
        endpoint = (DEFAULT_ENDPOINT_OLLAMA if provider == "ollama"
                    else DEFAULT_ENDPOINT_VLLM)
    config = GelabConfig(
        enabled=os.environ.get(ENV_ENABLED, "").strip().lower() in ("1", "true", "yes"),
        provider=provider,
        endpoint=endpoint,
        model=os.environ.get(ENV_MODEL, MODEL_ID).strip() or MODEL_ID,
        device=os.environ.get(ENV_DEVICE, "auto").strip().lower() or "auto",
        mcp_url=os.environ.get(ENV_MCP_URL, "").strip(),
    )
    # 只记“改了什么配置”，绝不记密钥——本模块根本不读密钥。
    logger.info(
        "gelab config loaded (version=%s enabled=%s provider=%s endpoint=%s "
        "model=%s device=%s mcp_configured=%s)",
        config.config_version, config.enabled, config.provider,
        config.endpoint, config.model, config.device, bool(config.mcp_url))
    return config


def describe_model() -> dict:
    """模型卡片（已核实事实，供前端/文档展示；数字不许改）。"""
    return {
        "model": MODEL_DISPLAY_NAME,
        "hf_id": MODEL_ID,
        "base": MODEL_BASE,
        "context_tokens": MODEL_CONTEXT_TOKENS,
        "context_note": "第三方数据，标注未在官方卡面亲见",
        "size_gb": {"fp": MODEL_SIZE_GB_FP, "int8": MODEL_SIZE_GB_INT8,
                    "int4": MODEL_SIZE_GB_INT4},
        "licenses": {"code": LICENSE_CODE, "weights": LICENSE_WEIGHTS,
                     "yadb": LICENSE_YADB,
                     "yadb_note": "YADB 为 LGPL v3，集成时须法务复核使用方式"},
    }
