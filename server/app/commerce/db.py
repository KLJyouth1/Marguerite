"""商业化层迁移与首启种子。

版本门与网关同款：**版本行存在 且 核心表齐全** 才跳过，否则整体重跑（DDL 幂等）。
种子只做 ``INSERT OR IGNORE``：已有运营数据不会被首启覆盖。
"""
from __future__ import annotations

from pathlib import Path

from app.multitenant.util import now_ms

SQL_PATH = Path(__file__).with_name("migrations") / "001_storefront.sql"
VERSION = "001_storefront"
CORE_TABLES = ("sf_models", "sf_plans", "sf_token_packs", "sf_schema_migrations")

RIGHTS = [
    ("workbench.file_intel", "文件智能", "workbench", "载入、改写、追问、折叠与二次加工本地文件", 10),
    ("workbench.memory", "分层记忆", "workbench", "工作记忆 / 会话记忆 / 长期记忆三层落盘与检索", 20),
    ("workbench.kb", "知识库", "workbench", "文档摄入、切片与语义检索", 30),
    ("workbench.llmlab", "LLM 实验台", "workbench", "分词、前向与采样可视化，可复现实验参数", 40),
    ("workbench.ttc", "TTC 预算推理", "workbench", "按预算分配推理算力并回读用量", 50),
    ("workbench.agentloop", "Agent 循环", "workbench", "工具调用、事件流与中断恢复", 60),
    ("workbench.experts", "专家团", "workbench", "多角色并行分析、团队编排与汇总", 70),
    ("workbench.research", "深度研究", "workbench", "多源检索、证据归并与结论草稿", 80),
    ("workbench.harness", "工具编排", "workbench", "Harness 适配器注册、派发与结果校验", 90),
    ("cloud.key", "云端密钥", "cloud", "签发可撤销的网关密钥，按密钥计量", 100),
    ("cloud.shared", "共享推理通道", "cloud", "使用平台共享通道，按优先级排队", 110),
    ("cloud.priority_queue", "优先队列", "cloud", "高峰期优先调度，降低排队时间", 120),
    ("cloud.dedicated", "独享通道", "cloud", "独立通道与独立配额，不与共享池争抢", 130),
    ("market.public", "公开资产", "market", "浏览与使用公开市场资产", 135),
    ("market.private", "私有资产", "market", "读取并下载私有市场资产", 140),
    ("support.community", "社区支持", "support", "社区答疑与版本公告", 150),
    ("support.priority", "优先工单", "support", "工作日优先响应工单", 160),
    ("support.sla", "SLA 与专属技术经理", "support", "合同化响应时限与专属技术对接", 170),
    ("governance.org", "组织工作区", "governance", "成员、席位与组织可见性资产", 180),
    ("governance.audit", "审计与导出", "governance", "操作审计、用量导出与对账", 190),
    ("governance.sso", "SSO 与目录同步", "governance", "企业身份接入与成员目录同步", 200),
]

PLANS = [
    {
        "code": "free", "name": "本地版", "tagline": "工作台全功能跑在你自己机器上",
        "monthly": 0, "yearly": 0, "tokens": 0, "rpm": 0, "concurrency": 0, "seats": 1,
        "key_limit": 0, "badge": "永久免费", "highlight": 0, "sort": 10,
        "models": [],
        "rights": ["workbench.file_intel", "workbench.memory", "workbench.kb",
                   "workbench.llmlab", "workbench.ttc", "market.public", "support.community"],
    },
    {
        "code": "creator", "name": "创作者", "tagline": "个人开发者的第一份云端额度",
        "monthly": 4900, "yearly": 49000, "tokens": 5_000_000, "rpm": 120,
        "concurrency": 3, "seats": 1, "key_limit": 2, "badge": "最受欢迎",
        "highlight": 1, "sort": 20,
        "models": ["marguerite-chat-lite", "marguerite-chat-pro"],
        "rights": ["workbench.file_intel", "workbench.memory", "workbench.kb",
                   "workbench.llmlab", "workbench.ttc", "workbench.agentloop",
                   "cloud.key", "cloud.shared", "market.public", "market.private",
                   "support.community"],
    },
    {
        "code": "pro", "name": "专业", "tagline": "把专家团、深度研究与工具编排全部打开",
        "monthly": 16900, "yearly": 169000, "tokens": 25_000_000, "rpm": 300,
        "concurrency": 8, "seats": 1, "key_limit": 5, "badge": "", "highlight": 0, "sort": 30,
        "models": ["marguerite-chat-lite", "marguerite-chat-pro", "marguerite-reasoning-pro"],
        "rights": ["workbench.file_intel", "workbench.memory", "workbench.kb",
                   "workbench.llmlab", "workbench.ttc", "workbench.agentloop",
                   "workbench.experts", "workbench.research", "workbench.harness",
                   "cloud.key", "cloud.shared", "cloud.priority_queue",
                   "market.public", "market.private",
                   "support.community", "support.priority"],
    },
    {
        "code": "studio", "name": "工作室", "tagline": "小团队共享一套额度与组织工作区",
        "monthly": 69900, "yearly": 699000, "tokens": 120_000_000, "rpm": 1000,
        "concurrency": 20, "seats": 5, "key_limit": 20, "badge": "", "highlight": 0, "sort": 40,
        "models": ["*"],
        "rights": ["workbench.file_intel", "workbench.memory", "workbench.kb",
                   "workbench.llmlab", "workbench.ttc", "workbench.agentloop",
                   "workbench.experts", "workbench.research", "workbench.harness",
                   "cloud.key", "cloud.shared", "cloud.priority_queue",
                   "market.public", "market.private",
                   "support.community", "support.priority",
                   "governance.org", "governance.audit"],
    },
    {
        "code": "enterprise", "name": "企业", "tagline": "独享通道、合同 SLA 与身份治理",
        "monthly": 0, "yearly": 0, "tokens": 600_000_000, "rpm": 3000,
        "concurrency": 64, "seats": 50, "key_limit": -1, "badge": "按需报价",
        "highlight": 0, "sort": 50,
        "models": ["*"],
        "rights": ["workbench.file_intel", "workbench.memory", "workbench.kb",
                   "workbench.llmlab", "workbench.ttc", "workbench.agentloop",
                   "workbench.experts", "workbench.research", "workbench.harness",
                   "cloud.key", "cloud.shared", "cloud.priority_queue", "cloud.dedicated",
                   "market.public", "market.private",
                   "support.community", "support.priority", "support.sla",
                   "governance.org", "governance.audit", "governance.sso"],
    },
]

MODELS = [
    {
        # 唯一已接入网关的云端模型。其余条目录为 draft，只作路线图，不能出现在公开目录。
        "id": "marguerite-m-lite", "display": "Marguerite M Lite", "family": "M",
        "version": "2026.11", "stage": "ga", "release": "2026-11-05",
        "context": 32768, "max_output": 4096,
        "capabilities": ["stream", "tools"],
        "summary": "低延迟通用对话，适合批量改写、摘要与结构化抽取。",
        "highlights": ["32K 上下文", "支持工具调用", "按量计费，无起订量"],
        "tiers": ["personal_commercial", "professional", "small_organization", "enterprise"],
        "input": 1_000_000, "output": 2_400_000, "cached": 0, "sort": 5, "status": "published",
    },
    {
        "id": "marguerite-chat-lite", "display": "Marguerite M Lite（预留）", "family": "M",
        "status": "draft",
        "version": "2026.11", "stage": "stable", "release": "2026-11-05",
        "context": 131072, "max_output": 8192,
        "capabilities": ["stream", "tools", "json"],
        "summary": "低延迟通用对话，适合批量改写、摘要与结构化抽取。",
        "highlights": ["首 token 延迟优先", "支持工具调用", "按量计费，无起订量"],
        "tiers": ["personal_commercial", "professional", "small_organization", "enterprise"],
        "input": 800_000, "output": 2_400_000, "cached": 200_000, "sort": 10,
    },
    {
        "id": "marguerite-chat-pro", "display": "Marguerite M Pro（预留）", "family": "M",
        "status": "draft",
        "version": "2026.11", "stage": "ga", "release": "2026-11-08",
        "context": 262144, "max_output": 16384,
        "capabilities": ["stream", "tools", "json", "vision"],
        "summary": "长上下文旗舰，覆盖读长文档、跨文件改写与多模态输入。",
        "highlights": ["262K 上下文", "视觉输入", "工具与 JSON 双模式"],
        "tiers": ["personal_commercial", "professional", "small_organization", "enterprise"],
        "input": 2_000_000, "output": 8_000_000, "cached": 500_000, "sort": 20,
    },
    {
        "id": "marguerite-reasoning-pro", "display": "Marguerite R1（预留）", "family": "R",
        "status": "draft",
        "version": "2026.11", "stage": "ga", "release": "2026-10-22",
        "context": 200_000, "max_output": 32768,
        "capabilities": ["stream", "tools", "reasoning"],
        "summary": "深度推理模型，面向代码审查、方案推演与长链路规划。",
        "highlights": ["推理链可控预算", "长程规划", "适合 Agent 主控"],
        "tiers": ["professional", "small_organization", "enterprise"],
        "input": 4_000_000, "output": 16_000_000, "cached": 1_000_000, "sort": 30,
    },
    {
        "id": "marguerite-m2", "display": "Marguerite M2（预留）", "family": "M",
        "status": "draft",
        "version": "2026.12-preview", "stage": "preview", "release": "2026-12-01",
        "context": 393216, "max_output": 24576,
        "capabilities": ["stream", "tools", "json", "vision", "reasoning"],
        "summary": "下一代统一模型，长上下文与推理合并到同一入口。",
        "highlights": ["384K 上下文", "推理与对话同价档", "灰度开放"],
        "tiers": ["professional", "small_organization", "enterprise"],
        "input": 3_000_000, "output": 12_000_000, "cached": 800_000, "sort": 40,
    },
    {
        "id": "marguerite-v2-vision", "display": "Marguerite V2 Vision（预留）", "family": "V",
        "status": "draft",
        "version": "2026.11", "stage": "ga", "release": "2026-11-01",
        "context": 131072, "max_output": 8192,
        "capabilities": ["stream", "vision", "json"],
        "summary": "截图理解、界面还原与图表读数，专为桌面工作台优化。",
        "highlights": ["界面元素识别", "图表转表格", "多图批量输入"],
        "tiers": ["professional", "small_organization", "enterprise"],
        "input": 3_000_000, "output": 12_000_000, "cached": 900_000, "sort": 50,
    },
]

PACKS = [
    ("pack_trial", "体验包", "先跑通一条完整链路", 2_000_000, 200_000, 900, "individual", "", 10,
     ["首次充值可用", "额度永久有效", "支持全部在售模型"]),
    ("pack_standard", "标准包", "个人开发者的主力包", 10_000_000, 1_000_000, 3900, "individual", "",
     20, ["含 10% 赠送额度", "支持流式与工具调用", "可开发票"]),
    ("pack_pro", "专业包", "长上下文与推理模型", 50_000_000, 7_000_000, 17900, "individual",
     "省 15%", 30, ["含 14% 赠送额度", "优先队列", "用量按日导出"]),
    ("pack_team", "团队包", "多人共享同一额度池", 200_000_000, 40_000_000, 65900, "organization",
     "团队首选", 40, ["含 20% 赠送额度", "组织额度池", "成员用量拆分"]),
    ("pack_scale", "规模包", "高并发生产负载", 1_000_000_000, 250_000_000, 299900, "organization",
     "规模价", 50, ["含 25% 赠送额度", "独享通道可选", "专属技术对接"]),
]


def _tables_present(connection) -> bool:
    rows = connection.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()
    present = {row[0] for row in rows}
    return all(name in present for name in CORE_TABLES)


def _applied(connection) -> bool:
    row = connection.execute(
        "SELECT 1 AS present FROM sf_schema_migrations WHERE version=?", (VERSION,)
    ).fetchone()
    return row is not None


def _apply_sql(connection) -> None:
    raw = SQL_PATH.read_text(encoding="utf-8")
    raw = "\n".join(line for line in raw.splitlines() if not line.strip().startswith("--"))
    for statement in (chunk.strip() for chunk in raw.split(";")):
        if statement:
            connection.execute(statement)


def _seed(connection, at: int) -> None:
    import json

    for key, name, category, description, sort in RIGHTS:
        connection.execute(
            "INSERT OR IGNORE INTO sf_rights(key,name,category,description,sort_order) VALUES(?,?,?,?,?)",
            (key, name, category, description, sort),
        )
    for plan in PLANS:
        connection.execute(
            """INSERT OR IGNORE INTO sf_plans
            (code,name,tagline,monthly_price_minor,yearly_price_minor,currency,token_quota,rpm,
             concurrency,seats,key_limit,model_ids_json,rights_json,badge,highlight,sort_order,
             active,created_at_ms,updated_at_ms)
            VALUES(?,?,?,?,?,'CNY',?,?,?,?,?,?,?,?,?,?,1,?,?)""",
            (plan["code"], plan["name"], plan["tagline"], plan["monthly"], plan["yearly"],
             plan["tokens"], plan["rpm"], plan["concurrency"], plan["seats"], plan["key_limit"],
             json.dumps(plan["models"], ensure_ascii=False), json.dumps(plan["rights"], ensure_ascii=False),
             plan["badge"], plan["highlight"], plan["sort"], at, at),
        )
    for model in MODELS:
        connection.execute(
            """INSERT OR IGNORE INTO sf_models
            (id,display_name,family,vendor,version,release_stage,release_date,context_window,
             max_output,capabilities_json,summary,highlights_json,tier_ids_json,status,sort_order,
             price_input_micros_per_mtok,price_output_micros_per_mtok,
             price_cached_input_micros_per_mtok,currency,created_at_ms,updated_at_ms)
            VALUES(?,?,?,'Marguerite',?,?,?,?,?,?,?,?,?,?,?,?,?,?, 'CNY',?,?)""",
            (model["id"], model["display"], model["family"], model["version"], model["stage"],
             model["release"], model["context"], model["max_output"],
             json.dumps(model["capabilities"], ensure_ascii=False), model["summary"],
             json.dumps(model["highlights"], ensure_ascii=False),
             json.dumps(model["tiers"], ensure_ascii=False), model.get("status", "draft"), model["sort"],
             model["input"], model["output"], model["cached"], at, at),
        )
    for pack_id, name, subtitle, tokens, bonus, price, scope, badge, sort, perks in PACKS:
        connection.execute(
            """INSERT OR IGNORE INTO sf_token_packs
            (id,name,subtitle,tokens,bonus_tokens,price_minor,currency,validity_days,scope,
             badge,perks_json,active,sort_order,created_at_ms,updated_at_ms)
            VALUES(?,?,?,?,?,?,'CNY',365,?,?,?,1,?,?,?)""",
            (pack_id, name, subtitle, tokens, bonus, price, scope, badge,
             json.dumps(perks, ensure_ascii=False), sort, at, at),
        )


def migrate_storefront(database) -> None:
    with database.transaction() as connection:
        if _tables_present(connection) and _applied(connection):
            return
        _apply_sql(connection)
        at = now_ms()
        _seed(connection, at)
        connection.execute(
            "INSERT OR REPLACE INTO sf_schema_migrations(version,applied_at_ms) VALUES(?,?)",
            (VERSION, at),
        )
