"""财务账本一阶段（阶段 1：账本与充值 / 消耗记账）。

依据（桥上原文）：
- docs/design/financial-system-2026-11-30.md §2 / §6 阶段 1（主文档）
- docs/design/financial-data-model-2026-11-30.md §2.1–§2.2（字段级定义）
- 落地说明：docs/design/financial-ledger-stage1-2026-11-30.md

只做阶段 1：三张账本表（积分账户 + 积分流水 + 科目字典）、幂等、
负余额保护、审计日志。**不做**阶段 2–4（分成 / 提现 / 对账报表 /
支付合规），**不接真实支付**（无商户号，微信 / 支付宝后续才接入；
本模块绝不调任何支付接口、不做真实收付钱动作）。

关键落地决策（详见落地说明 §1–§2）：
1. 不另建 ``mt_cash_ledger``：002_billing 的 ``mt_ledger_entries``
   已是通用复式总账，字段比数据模型 §2.2.2 的 ``mt_cash_ledger``
   只多不少；现金分录写 ``mt_ledger_entries``，科目由
   ``mt_chart_of_accounts.code`` 映射到 ``mt_accounts`` 平台行。
2. 余额下限为 0（已定口径，2026-11-30；旧口径“余额可到 -500”已废止）：
   结算扣到 0 为止，余额永不为负；宽限 -50 只是预检放行额度
   （``can_start_task``：余额 - 预估 >= -50 即可开工），不是余额下限；
   欠账上限 500 只在 ``mt_deferred_debts`` 表里执行（决定 3，迁移 012）：
   超支的积分记该表，下次充值先按时间顺序整笔抵扣。数据模型 §2.1.1 /
   §3.4 的 ``CHECK >= 0`` 是对的；011 迁移里的 ``CHECK >= -500`` 由
   新迁移 013 改回 ``>= 0``（011 已上桥，只追加不修改）。
   调用方现状（2026-11-30 核查）：在本次拉取的 server 文件
   （relay.py、relay_credits.py、engine.py、db.py）中，未见任何模块
   import 本模块或调用 post_credit / consume_points / can_start_task /
   record_manual_recharge（relay.py 走 mt_quota_balances +
   relay_credits，不走本账本）。因此本次改动只按函数契约改，不假设
   调用方；谁调 consume_points、充值流程何时调欠账结清，待后续接线
   工作另行验证。
3. 审计“七类”在两份设计稿里实际都列了 8 项（多出“欠账豁免”），
   本模块按 8 项实现，并注明计数出入。

调用约定：
- ``conn`` 是鸭子类型连接：``execute(sql, params)`` 返回带
  ``fetchone`` / ``fetchall`` / ``rowcount`` 的游标，另有
  ``commit()`` / ``rollback()``。原生 ``sqlite3`` 连接直接可用；
  经 ``app.multitenant.db.Connection`` 使用时，DDL 翻译走 sqlcompat，
  DML 形态均为已枚举的 ``?`` 占位符 + 标准 SQL。
- 默认 ``commit=True``：函数成功后提交。调用方自有事务时（如
  MySQL 下 ``Database.transaction()``）传 ``commit=False``，由调用方
  提交；此时函数内仍做 ``rollback()`` 的失败回滚由调用方接管——
  因此 ``commit=False`` 的调用方必须自己处理异常回滚。
- 金额一律整数分、积分一律整数、比例一律基点整数；币种只接受 CNY
  （多币种是阶段 4 之后的事，见数据模型 §5.3）。
- 银行卡只存后四位、实名只存掩码：本模块不收、不存完整卡号与
  身份证号；审计日志的 ``before`` / ``after`` 由调用方先脱敏再传，
  本模块只校验“给了改前改后值”，不替调用方脱敏。
"""

from __future__ import annotations

import json
import sqlite3
import time
import uuid

__all__ = [
    "LedgerError",
    "MAX_DEBT_POINTS",
    "BALANCE_FLOOR",
    "GRACE_ALLOWANCE_POINTS",
    "allocate_recharge_to_debts",
    "open_deferred_total",
    "settle_deferred_debts_on_recharge",
    "BOOKKEEPING_ENTITY",
    "CHART_OF_ACCOUNTS",
    "AUDIT_ACTIONS",
    "CREDIT_KINDS",
    "CASH_BUSINESS_TYPES",
    "make_idempotency_key",
    "ensure_chart_of_accounts",
    "post_credit",
    "consume_points",
    "can_start_task",
    "record_manual_recharge",
    "reverse_credit",
    "post_cash_group",
    "write_audit",
    "verify_credit_balance",
    "verify_cash_group",
    "list_credit_ledger",
]

# ---------------------------------------------------------------------------
# 常量
# ---------------------------------------------------------------------------

#: 余额下限（积分）：已定口径，余额永不为负。结算扣到 0 为止。
BALANCE_FLOOR = 0

#: 预检放行额度（积分）：余额 - 预估 >= -50 即可开工。宽限只是预检
#: 放行额度，不是余额下限；与 relay_credits.CREDIT_OVERDRAFT_LIMIT
#: 同值 50，两处须保持一致（改一处必须改另一处 + engine.py 的锚点注释）。
GRACE_ALLOWANCE_POINTS = 50

#: 单用户未结递延欠账上限（积分）：只在 mt_deferred_debts 表里执行
#: （未结合计 <= 500）；不是余额下限，余额下限是 0（见 BALANCE_FLOOR）。
#: 主文档 §2.5 建议值 500，待 Noah / 会计确认；阶段 1 按 500 实现
#: （任务要求），调整时只改这一处 + 落地说明。
MAX_DEBT_POINTS = 500

#: 记账主体：公司（Noah 2026-11-30 00:58 已定，有对公账户）。
#: 来源见落地说明 §5；设计稿附录 A 第 11 项已同步更新。
BOOKKEEPING_ENTITY = "公司"

#: 币种：阶段 1 只接受 CNY。
CURRENCY = "CNY"

#: 乐观锁重试上限（数据模型 §3.3：最多 3 次，之后报系统繁忙，不静默重扣）。
MAX_OPTIMISTIC_RETRIES = 3

#: 积分流水 kind（数据模型 §2.1.2）。
CREDIT_KINDS = ("recharge", "consume", "refund", "reversal", "grant")

#: 现金分录业务类型（主文档 §2.3 mt_cash_ledger.business_type 枚举）。
CASH_BUSINESS_TYPES = (
    "recharge",
    "subscription",
    "point_consume",
    "marketplace_sale",
    "creator_payout",
    "refund",
    "reversal",
    "channel_fee",
    "upstream_bill",
)

#: 审计日志覆盖的人工操作。两份设计稿都写“七类”却各列 8 项
#: （人工调积分、冲正、退款审核、提现审核、分成比例修改、门槛修改、
#: 黑名单、欠账豁免），本模块按实际 8 项实现。
AUDIT_ACTIONS = (
    "credit_adjust",  # 人工调积分
    "reversal",  # 冲正
    "refund_review",  # 退款审核
    "payout_review",  # 提现审核
    "share_rule_change",  # 分成比例修改
    "threshold_change",  # 门槛修改
    "blacklist",  # 黑名单
    "debt_waiver",  # 欠账豁免
)

#: 最小可用科目表（数据模型 §2.2.1）：编码、名称、类别、借贷方向。
#: 借贷方向按会计惯例：资产 / 成本借增贷减，负债 / 收入贷增借减。
CHART_OF_ACCOUNTS = (
    ("1001", "渠道备付金（微信/支付宝待结算户）", "asset", "debit"),
    ("1002", "银行存款", "asset", "debit"),
    ("2001", "预收账款—订阅", "liability", "credit"),
    ("2002", "预收账款—积分充值", "liability", "credit"),
    ("2003", "应付分成—创作者", "liability", "credit"),
    ("2004", "应付提现", "liability", "credit"),
    ("6001", "主营业务收入—订阅", "income", "credit"),
    ("6002", "主营业务收入—积分消耗", "income", "credit"),
    ("6003", "主营业务收入—集市抽成", "income", "credit"),
    ("5001", "主营业务成本—上游模型", "cost", "debit"),
    ("5002", "渠道手续费", "cost", "debit"),
    ("5003", "分成成本—创作者", "cost", "debit"),
    ("5004", "提现手续费", "cost", "debit"),
)


class LedgerError(Exception):
    """账本业务错误（不是 500：调用方应按 code 返回业务错误码）。"""

    def __init__(self, code: str, message: str):
        super().__init__(message)
        self.code = code


# ---------------------------------------------------------------------------
# 小工具
# ---------------------------------------------------------------------------


def now_ms() -> int:
    """毫秒时间戳（业务时区 Asia/Shanghai 只用于展示，不参与存储）。"""
    return int(time.time() * 1000)


def new_id() -> str:
    """不透明 ID（与现有 mt_* 表的 new_id 风格一致）。"""
    return uuid.uuid4().hex


def _row_dict(cursor, row) -> dict | None:
    """把一行（sqlite3.Row 或 tuple）转成 dict；无行返回 None。"""
    if row is None:
        return None
    if isinstance(row, dict):
        return dict(row)
    if hasattr(row, "keys"):
        try:
            return {key: row[key] for key in row.keys()}
        except Exception:
            pass
    columns = [d[0] for d in cursor.description] if cursor.description else []
    return dict(zip(columns, row))


def _fetchone(conn, sql: str, params=()) -> dict | None:
    cursor = conn.execute(sql, params)
    return _row_dict(cursor, cursor.fetchone())


def _fetchall(conn, sql: str, params=()) -> list[dict]:
    cursor = conn.execute(sql, params)
    return [_row_dict(cursor, row) for row in cursor.fetchall()]


def make_idempotency_key(kind: str, business_id: str, provider_order_id: str | None = None) -> str:
    """幂等键：``business_type:business_id:provider_order_id``（主文档 §2.4）。

    无渠道单号时（阶段 1 无真实支付，恒为空）键为 ``kind:business_id``。
    各段内不许含 ``:``，否则键无法解析、调用方必须先清洗。
    """
    if not kind or not business_id:
        raise LedgerError("IDEMPOTENCY_KEY_INVALID", "幂等键的业务类型与业务单号均不能为空")
    for part in (kind, business_id, provider_order_id or ""):
        if ":" in part:
            raise LedgerError("IDEMPOTENCY_KEY_INVALID", "幂等键各段内不许含 ':'")
    if provider_order_id:
        return f"{kind}:{business_id}:{provider_order_id}"
    return f"{kind}:{business_id}"


# ---------------------------------------------------------------------------
# 科目字典
# ---------------------------------------------------------------------------


def ensure_chart_of_accounts(conn, commit: bool = True) -> dict:
    """幂等播种科目字典与对应的 mt_accounts 平台行。

    ``mt_chart_of_accounts`` 存科目定义；``mt_ledger_entries`` 的
    ``account_id`` 是外键，必须指向 ``mt_accounts`` 的行，因此每个
    科目同时在 ``mt_accounts``（owner_type='platform'）占一行。
    已存在的行不覆盖（科目编码稳定不改）。
    """
    now = now_ms()
    seeded_charts = 0
    seeded_accounts = 0
    try:
        for code, name, kind, normal_side in CHART_OF_ACCOUNTS:
            row = _fetchone(conn, "SELECT code FROM mt_chart_of_accounts WHERE code=?", (code,))
            if row is None:
                conn.execute(
                    "INSERT INTO mt_chart_of_accounts"
                    "(code,name,kind,parent_code,active,created_at_ms,updated_at_ms)"
                    " VALUES(?,?,?,NULL,1,?,?)",
                    (code, name, kind, now, now),
                )
                seeded_charts += 1
            acct = _fetchone(
                conn,
                "SELECT id FROM mt_accounts WHERE code=? AND owner_type='platform'",
                (code,),
            )
            if acct is None:
                conn.execute(
                    "INSERT INTO mt_accounts"
                    "(id,owner_type,org_id,code,name,currency,normal_side,"
                    " balance_minor,created_at_ms,updated_at_ms)"
                    " VALUES(?,?,?,?,?,?,?,0,?,?)",
                    (new_id(), "platform", None, code, name, CURRENCY, normal_side, now, now),
                )
                seeded_accounts += 1
        if commit:
            conn.commit()
    except Exception:
        conn.rollback()
        raise
    return {"seeded_charts": seeded_charts, "seeded_accounts": seeded_accounts}


# ---------------------------------------------------------------------------
# 积分账本
# ---------------------------------------------------------------------------


def _get_or_create_credit_account(conn, org_id: str, now: int) -> dict:
    row = _fetchone(conn, "SELECT * FROM mt_credit_accounts WHERE org_id=?", (org_id,))
    if row is not None:
        return row
    conn.execute(
        "INSERT INTO mt_credit_accounts"
        "(org_id,balance,frozen,total_recharged,total_consumed,total_refunded,"
        " total_granted,version,currency,created_at_ms,updated_at_ms)"
        " VALUES(?,0,0,0,0,0,0,0,'CNY',?,?)",
        (org_id, now, now),
    )
    row = _fetchone(conn, "SELECT * FROM mt_credit_accounts WHERE org_id=?", (org_id,))
    if row is None:  # pragma: no cover - 插入后立即读不到只可能是外键失败
        raise LedgerError("ACCOUNT_CREATE_FAILED", f"积分账户创建失败：{org_id}")
    return row


def _totals_delta(kind: str, delta: int) -> dict:
    """按 kind 累加对应的累计计数器（只增不减，见数据模型 §2.1.1）。"""
    if kind == "recharge":
        return {"total_recharged": delta}
    if kind == "consume":
        return {"total_consumed": -delta}
    if kind == "refund":
        return {"total_refunded": -delta if delta < 0 else delta}
    if kind == "grant":
        return {"total_granted": delta}
    return {}  # reversal 不动累计口径（冲正只冲余额，不改“累计充值/消耗”）


def allocate_recharge_to_debts(debts, recharge_credits: int) -> dict:
    """充值抵扣未结欠账的纯计算：按创建时间顺序逐笔结清（决定 3）。

    与 ``relay_credits.allocate_recharge_to_debts`` 同口径、同返回值，
    两处须保持一致，不另造一套：``debts`` 是未结欠账行，每行含 ``id`` /
    ``credits``（正整数）/ ``created_at_ms``；返回 ``{"settled":
    [{"id", "credits"}], "settled_credits": int, "remaining_credits":
    int}``——``remaining_credits`` 是抵扣完后才能记入余额的部分。
    只做纯计算，不碰数据库。只整笔结清：剩余充值不够整笔结清下一笔时
    即停止，剩余部分记入余额，不拆笔、不跳过（拆笔会改写欠账行金额，
    丢了原始欠账数）。
    """
    remaining = max(0, int(recharge_credits))
    ordered = sorted(
        (d for d in (debts or []) if int(d.get("credits", 0)) > 0),
        key=lambda d: (int(d.get("created_at_ms", 0)), str(d.get("id", ""))),
    )
    settled: list[dict] = []
    settled_credits = 0
    for debt in ordered:
        amount = int(debt["credits"])
        if remaining < amount:
            break
        settled.append({"id": str(debt["id"]), "credits": amount})
        settled_credits += amount
        remaining -= amount
    return {
        "settled": settled,
        "settled_credits": settled_credits,
        "remaining_credits": remaining,
    }


def open_deferred_total(conn, user_id: str) -> int:
    """该用户未结欠账合计（积分，mt_deferred_debts status='open' 之和）。

    表不存在时（012 未应用）返回 0；调用方在需要写欠账的路径上须先经
    ``_require_deferred_table`` 显式报错，不许把“表不存在”当成“无欠账”。
    """
    try:
        row = _fetchone(
            conn,
            "SELECT COALESCE(SUM(credits),0) AS total FROM mt_deferred_debts "
            "WHERE user_id=? AND status='open'",
            (user_id,),
        )
    except Exception:
        return 0
    return int(row["total"]) if row is not None else 0


def _require_deferred_table(conn) -> None:
    """写欠账前确认 mt_deferred_debts 表存在（012 已应用）。

    表不存在时抛错、不静默丢欠账：欠账是负债，不许在无表可记的情况下
    把缺口一扣了之或假装没发生。
    """
    try:
        _fetchone(conn, "SELECT 1 AS present FROM mt_deferred_debts LIMIT 1")
    except Exception as exc:
        raise LedgerError(
            "DEFERRED_DEBT_TABLE_MISSING",
            "mt_deferred_debts 表不存在：请先应用 012 迁移再结算超支部分",
        ) from exc


def _record_deferred_debt(conn, *, user_id: str, org_id: str | None,
                          credits: int, source_task_id: str, now: int) -> dict:
    """记一笔递延欠账进 mt_deferred_debts（决定 3）。

    ``credits`` 必须是正整数；同一 (user_id, source_task_id) 只记一次
    （UNIQUE 约束；撞键时返回已存在的行，不抛错）。欠账是负债表，
    不是余额表：只追加行，不改任何账本流水。返回 ``{"recorded": bool,
    "row": dict | None}``。
    """
    try:
        conn.execute(
            "INSERT INTO mt_deferred_debts"
            "(id,user_id,org_id,credits,source_task_id,created_at_ms,"
            " settled_at_ms,status)"
            " VALUES(?,?,?,?,?,?,NULL,'open')",
            (new_id(), user_id, org_id, int(credits), source_task_id, now),
        )
        # 是否记上以实际读到的行判定，不依赖各驱动的 rowcount 口径。
        row = _fetchone(
            conn,
            "SELECT * FROM mt_deferred_debts WHERE user_id=? AND source_task_id=?",
            (user_id, source_task_id),
        )
        return {"recorded": row is not None, "row": row}
    except sqlite3.IntegrityError:
        # UNIQUE (user_id, source_task_id) 撞键：此前已记过同一笔欠账。
        row = _fetchone(
            conn,
            "SELECT * FROM mt_deferred_debts WHERE user_id=? AND source_task_id=?",
            (user_id, source_task_id),
        )
        return {"recorded": False, "row": row}


def settle_deferred_debts_on_recharge(conn, *, user_id: str,
                                      recharge_credits: int, now: int) -> dict:
    """充值抵扣：按创建时间顺序结清未结欠账（决定 3）。

    抵扣完余额才增加——返回的 ``remaining_credits`` 才是可入账的充值
    余额，调用方只把这部分记入积分余额。分配口径复用
    ``allocate_recharge_to_debts``（与 relay_credits 同口径）；
    只整笔结清，不够结清下一笔时剩余部分记入余额。表不存在时（012
    未应用）视作无欠账、原样返回（无欠账可抵扣；欠账不可能存在于
    无表之时）。结清的行把状态置 ``settled`` 并写 settled_at_ms；
    账本流水（mt_credit_ledger）仍只追加、不修改。
    """
    remaining = max(0, int(recharge_credits))
    if not user_id or remaining <= 0:
        return {"settled": [], "settled_credits": 0,
                "remaining_credits": remaining}
    try:
        rows = _fetchall(
            conn,
            "SELECT id,credits,created_at_ms FROM mt_deferred_debts "
            "WHERE user_id=? AND status='open' "
            "ORDER BY created_at_ms ASC, id ASC",
            (user_id,),
        )
    except Exception:
        return {"settled": [], "settled_credits": 0,
                "remaining_credits": remaining}
    debts = [{"id": str(r["id"]), "credits": int(r["credits"]),
              "created_at_ms": int(r["created_at_ms"])} for r in rows]
    plan = allocate_recharge_to_debts(debts, remaining)
    if not plan["settled"]:
        return plan
    for item in plan["settled"]:
        conn.execute(
            "UPDATE mt_deferred_debts SET status='settled', settled_at_ms=? "
            "WHERE id=? AND status='open'",
            (now, item["id"]),
        )
    return plan


def post_credit(
    conn,
    *,
    org_id: str,
    user_id: str,
    kind: str,
    delta: int,
    business_id: str,
    provider_order_id: str | None = None,
    reason: str,
    order_id: str | None = None,
    task_id: str | None = None,
    source_type: str | None = None,
    source_id: str | None = None,
    billing_snapshot: dict | None = None,
    commit: bool = True,
) -> dict:
    """写一笔积分流水（单式流水 + 余额表同步更新，同一事务）。

    已定口径（余额下限 0；宽限 -50 只是预检放行额度；欠账上限 500 只在
    mt_deferred_debts 执行）：
    - 余额永不为负：任何一笔入账后余额 < 0 都拒绝（``kind='refund'`` 沿用
      ``REFUND_OVERDRAFT``，其余 kind 用 ``BALANCE_FLOOR_ZERO``）。
    - ``kind='consume'``：余额只扣到 0 为止（实扣 ``charged_points``），
      缺口记一笔递延欠账进 ``mt_deferred_debts``（``source_task_id`` 为
      ``task_id``，无 task_id 时取 business_id；同一来源只记一次）。
      未结欠账合计 + 本次缺口 > 500 时整笔拒绝（``DEBT_LIMIT_EXCEEDED``），
      不扣余额、不记欠账。失败请求 0 扣由调用方保证（无 usage 不结算）。
    - ``kind='recharge'``：先按创建时间顺序整笔结清未结欠账（只整笔结清，
      不够结清下一笔即停，剩余记入余额），只有抵扣后的剩余部分才写入
      积分余额与本笔流水；全部被抵扣时（剩余为 0）不写流水行，只返回
      结清结果（已知限制见 record_manual_recharge）。
    - 幂等：同一组织内同一幂等键重复提交只记一笔，返回原记录
      （``replayed=True``）。实扣为 0 的消费（余额为 0、全额递延）不写
      流水行，幂等凭同一 ``source_task_id`` 的欠账行识别。
    - 返回的 ``debt_points`` 是本次操作后该用户的未结欠账合计（不再是
      旧口径的 ``max(0, -balance)``）；``debt_offset_points`` 是本次充值
      实际结清的欠账积分（消费时为 0）。``total_consumed`` 计已交付的
      全部服务量（含递延部分），``total_recharged`` 计实际到账的全部
      充值；流水行的 delta 只记净余额变动，因此对账
      ``verify_credit_balance``（余额 = 流水 delta 加总、balance_after
      逐笔连续）仍然成立。
    """
    if kind not in CREDIT_KINDS:
        raise LedgerError("CREDIT_KIND_INVALID", f"未知的积分流水类型：{kind}")
    if not isinstance(delta, int) or delta == 0:
        raise LedgerError("CREDIT_DELTA_INVALID", "积分变动量必须是非 0 整数（无变动不写流水）")
    if not reason:
        raise LedgerError("CREDIT_REASON_REQUIRED", "积分流水必须写人可读原因")
    if billing_snapshot is not None and kind != "consume":
        raise LedgerError(
            "BILLING_SNAPSHOT_MISUSE", "计费快照只允许 kind='consume' 的流水携带"
        )
    key = make_idempotency_key(kind, business_id, provider_order_id)
    source_type = source_type or kind
    source_id = source_id or business_id

    for attempt in range(MAX_OPTIMISTIC_RETRIES + 1):
        try:
            existing = _fetchone(
                conn,
                "SELECT * FROM mt_credit_ledger WHERE org_id=? AND idempotency_key=?",
                (org_id, key),
            )
            if existing is not None:
                if commit:
                    conn.commit()  # 无写操作，仅结束可能存在的读事务
                return {"replayed": True, "row": existing, "balance_after": existing["balance_after"],
                        "debt_points": open_deferred_total(conn, user_id)}

            now = now_ms()
            account = _get_or_create_credit_account(conn, org_id, now)
            # 同一组织内 created_at_ms 严格递增：毫秒碰撞时 +1，保证
            # 流水顺序与 balance_after 链可按时间判定（对账 C2 用）。
            max_row = _fetchone(
                conn,
                "SELECT MAX(created_at_ms) AS m FROM mt_credit_ledger WHERE org_id=?",
                (org_id,),
            )
            if max_row and max_row["m"] is not None:
                now = max(now, int(max_row["m"]) + 1)
            # 欠账行的时间戳同样严格递增（充值抵扣按 created_at_ms 排序，
            # 毫秒碰撞会让“先到先得”变成按 id 随机排）。表不存在时（012
            # 未应用）跳过——此时也不可能有欠账行。
            try:
                debt_max_row = _fetchone(
                    conn,
                    "SELECT MAX(created_at_ms) AS m FROM mt_deferred_debts WHERE user_id=?",
                    (user_id,),
                )
            except Exception:
                debt_max_row = None
            if debt_max_row and debt_max_row["m"] is not None:
                now = max(now, int(debt_max_row["m"]) + 1)
            old_balance = int(account["balance"])
            source_task_id = task_id or business_id

            # ---- 按 kind 分流：算出净余额变动 effective_delta 与欠账动作 ----
            charged_points = 0
            deferred_credits = 0
            debt_recorded = False
            settled_debts: list[dict] = []
            settled_credits = 0
            recharge_points = 0
            totals_source_delta = delta
            if kind == "consume":
                points = -delta
                charged_points = min(points, old_balance)
                deferred_credits = points - charged_points
                if deferred_credits > 0:
                    _require_deferred_table(conn)
                    # 幂等：同一来源的欠账行已存在（上次实扣为 0、无流水行）。
                    prior = _fetchone(
                        conn,
                        "SELECT * FROM mt_deferred_debts WHERE user_id=? AND source_task_id=?",
                        (user_id, source_task_id),
                    )
                    if prior is not None:
                        if commit:
                            conn.commit()
                        return {
                            "replayed": True,
                            "row": None,
                            "balance_after": old_balance,
                            "charged_points": 0,
                            "deferred_credits": int(prior["credits"]),
                            "debt_recorded": True,
                            "debt_points": open_deferred_total(conn, user_id),
                            "debt_offset_points": 0,
                        }
                    open_total = open_deferred_total(conn, user_id)
                    if open_total + deferred_credits > MAX_DEBT_POINTS:
                        raise LedgerError(
                            "DEBT_LIMIT_EXCEEDED",
                            f"单用户未结欠账上限 {MAX_DEBT_POINTS} 积分：已有未结 {open_total} 积分，"
                            f"本次缺口 {deferred_credits} 积分，合计超限，请先充值补足再继续",
                        )
                    recorded = _record_deferred_debt(
                        conn, user_id=user_id, org_id=org_id, credits=deferred_credits,
                        source_task_id=source_task_id, now=now,
                    )
                    debt_recorded = bool(recorded["recorded"] or recorded["row"] is not None)
                effective_delta = -charged_points
                # total_consumed 计已交付的全部服务量（含递延部分），
                # 与旧口径一致；余额只扣实扣部分。
                totals_source_delta = delta
            elif kind == "recharge":
                recharge_points = delta
                plan = settle_deferred_debts_on_recharge(
                    conn, user_id=user_id, recharge_credits=delta, now=now,
                )
                settled_debts = plan["settled"]
                settled_credits = plan["settled_credits"]
                effective_delta = plan["remaining_credits"]
                # total_recharged 计实际到账的全部充值；余额只进抵扣后剩余。
                totals_source_delta = delta
            else:
                if old_balance + delta < 0:
                    if kind == "refund":
                        raise LedgerError(
                            "REFUND_OVERDRAFT",
                            "退款扣积分不许透支：可退的只是未消耗部分对应的积分",
                        )
                    raise LedgerError(
                        "BALANCE_FLOOR_ZERO",
                        f"余额下限为 0：本次变动后余额为 {old_balance + delta}，拒绝入账",
                    )
                effective_delta = delta
                totals_source_delta = delta
            new_balance = old_balance + effective_delta
            if new_balance < 0:  # 纵深防御：任何路径都不许写出负余额
                raise LedgerError(
                    "BALANCE_FLOOR_ZERO",
                    f"余额下限为 0：本次变动后余额为 {new_balance}，拒绝入账",
                )

            # 净变动为 0 时不写流水行（delta <> 0 的 CHECK 也不许写 0 行）：
            # 消费全额递延（余额为 0）或充值全额抵扣欠账时，欠账动作本身
            # 已在同一事务内完成提交；余额表无变化，不 bump 版本。
            if effective_delta == 0:
                if commit:
                    conn.commit()
                return {
                    "replayed": False,
                    "row": None,
                    "balance_after": new_balance,
                    "debt_points": open_deferred_total(conn, user_id),
                    "debt_offset_points": settled_credits,
                    "charged_points": charged_points,
                    "deferred_credits": deferred_credits,
                    "debt_recorded": debt_recorded,
                    "settled_debts": settled_debts,
                    "settled_credits": settled_credits,
                    "recharge_points": recharge_points,
                }

            row_id = new_id()
            conn.execute(
                "INSERT INTO mt_credit_ledger"
                "(id,org_id,user_id,kind,delta,balance_after,idempotency_key,"
                " order_id,task_id,source_type,source_id,billing_snapshot_json,"
                " reason,created_at_ms)"
                " VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
                (
                    row_id,
                    org_id,
                    user_id,
                    kind,
                    effective_delta,
                    new_balance,
                    key,
                    order_id,
                    task_id,
                    source_type,
                    source_id,
                    json.dumps(billing_snapshot, ensure_ascii=False) if billing_snapshot else None,
                    reason,
                    now,
                ),
            )
            totals = _totals_delta(kind, totals_source_delta)
            set_clause = "balance=?,version=version+1,updated_at_ms=?"
            params: list = [new_balance, now]
            for column, amount in totals.items():
                set_clause += f",{column}={column}+?"
                params.append(amount)
            params.extend([org_id, int(account["version"])])
            cursor = conn.execute(
                f"UPDATE mt_credit_accounts SET {set_clause} WHERE org_id=? AND version=?",
                tuple(params),
            )
            if cursor.rowcount == 0:
                # 并发改过余额：回滚本事务，重试整笔（最多 3 次）。
                conn.rollback()
                if attempt == MAX_OPTIMISTIC_RETRIES:
                    raise LedgerError(
                        "ACCOUNT_VERSION_CONFLICT",
                        "系统繁忙请重试（余额并发冲突，重试已耗尽；未重复扣费）",
                    )
                continue
            if commit:
                conn.commit()
            row = _fetchone(conn, "SELECT * FROM mt_credit_ledger WHERE id=?", (row_id,))
            return {
                "replayed": False,
                "row": row,
                "balance_after": new_balance,
                "debt_points": open_deferred_total(conn, user_id),
                "debt_offset_points": settled_credits,
                "charged_points": charged_points,
                "deferred_credits": deferred_credits,
                "debt_recorded": debt_recorded,
                "settled_debts": settled_debts,
                "settled_credits": settled_credits,
                "recharge_points": recharge_points,
            }
        except LedgerError:
            conn.rollback()
            raise
        except sqlite3.IntegrityError:
            # 唯一键撞键（并发重复提交）：回滚后读原记录返回，不报 500。
            conn.rollback()
            existing = _fetchone(
                conn,
                "SELECT * FROM mt_credit_ledger WHERE org_id=? AND idempotency_key=?",
                (org_id, key),
            )
            if existing is not None:
                return {"replayed": True, "row": existing, "balance_after": existing["balance_after"],
                        "debt_points": open_deferred_total(conn, user_id)}
            raise


def can_start_task(conn, org_id: str, points: int) -> dict:
    """任务开始前判断：按预估积分检查是否可开工（只读，不写账）。

    已定口径：
    - 余额下限为 0，余额永不为负；宽限 -50 只是预检放行额度：余额 - 预估
      >= -50 即可开工（跑完再结算，结算时余额扣到 0、缺口记递延）。
    - 欠账上限 500 只在 mt_deferred_debts 按用户执行（未结合计 >= 500
      即拦截新任务，见 relay_credits.deferred_debt_blocked / relay 预检）。
      本函数签名只有 org_id、没有 user_id，查不到按用户的未结欠账，
      因此不执行该项检查——调用方须另行按用户查未结欠账（relay 预检已做）。
    """
    if not isinstance(points, int) or points <= 0:
        raise LedgerError("TASK_POINTS_INVALID", "任务预估积分必须是正整数")
    row = _fetchone(conn, "SELECT balance FROM mt_credit_accounts WHERE org_id=?", (org_id,))
    balance = int(row["balance"]) if row else 0
    projected = balance - points
    allowed = projected >= -GRACE_ALLOWANCE_POINTS
    return {
        "allowed": allowed,
        "balance": balance,
        "projected_balance": projected,
        "balance_floor": BALANCE_FLOOR,
        "grace_allowance_points": GRACE_ALLOWANCE_POINTS,
        "is_grace": bool(allowed and projected < 0),
        "max_debt_points": MAX_DEBT_POINTS,  # 递延欠账上限（表内执行），不是余额下限
        "reason": None
        if allowed
        else f"余额不足：按宽限 -50 仍不够开工（余额 {balance}，预估 {points}），请先充值补足",
    }


def consume_points(
    conn,
    *,
    org_id: str,
    user_id: str,
    task_id: str,
    points: int,
    reason: str = "relay-按量计费",
    billing_snapshot: dict | None = None,
    commit: bool = True,
) -> dict:
    """relay / 集市消耗扣积分（kind='consume'）。

    任务进行中余额耗尽**不中途打断**：余额只扣到 0 为止，超出的消耗
    记一笔递延欠账进 ``mt_deferred_debts``（见 post_credit），返回
    ``deferred_credits`` / ``debt_points`` 供调用方在任务完成后提示
    用户“本次任务超支 X 积分，已记欠账，请充值补足”。未结欠账合计 +
    本次缺口超过上限 500 时整笔拒绝入账（``DEBT_LIMIT_EXCEEDED``）。
    """
    if not isinstance(points, int) or points <= 0:
        raise LedgerError("CONSUME_POINTS_INVALID", "消耗积分必须是正整数")
    return post_credit(
        conn,
        org_id=org_id,
        user_id=user_id,
        kind="consume",
        delta=-points,
        business_id=task_id,
        reason=reason,
        task_id=task_id,
        source_type="task",
        source_id=task_id,
        billing_snapshot=billing_snapshot,
        commit=commit,
    )


def record_manual_recharge(
    conn,
    *,
    org_id: str,
    user_id: str,
    points: int,
    amount_minor: int,
    business_id: str,
    reason: str = "充值到账（手工/沙箱记账，未接真实支付）",
    commit: bool = True,
) -> dict:
    """手工 / 沙箱充值到账：只写积分流水，不写现金分录。

    诚实边界：阶段 1 没有真实支付渠道，现金分录（借银行存款 /
    贷预收账款—积分充值）只能由真实渠道回调触发，那是阶段 4 的事。
    本函数只记“积分已到账”这一半，并如实返回 ``cash_recorded=False``
    与原因；调用方不得把它展示成“已收款”。``amount_minor`` 仅作
    备查记录（不参与任何现金分录），必须是整数分。

    欠账抵扣：充值先按时间顺序整笔结清该用户的未结欠账（见 post_credit），
    只有剩余部分才进余额；返回的 ``debt_offset_points`` / ``settled_credits``
    是实际结清的欠账积分。已知限制：充值被欠账全额抵扣（剩余为 0）时
    不写 mt_credit_ledger 行，幂等凭流水行识别的调用方重放同一
    business_id 会再次入账——调用方须以订单幂等键自行防重放（充值流程
    的订单层幂等），或待后续接线补一个充值结算记录。
    """
    if not isinstance(points, int) or points <= 0:
        raise LedgerError("RECHARGE_POINTS_INVALID", "充值积分必须是正整数")
    if not isinstance(amount_minor, int) or amount_minor < 0:
        raise LedgerError("RECHARGE_AMOUNT_INVALID", "充值金额必须是整数分（>=0）")
    result = post_credit(
        conn,
        org_id=org_id,
        user_id=user_id,
        kind="recharge",
        delta=points,
        business_id=business_id,
        reason=reason,
        order_id=business_id,
        source_type="order",
        source_id=business_id,
        commit=commit,
    )
    result["cash_recorded"] = False
    result["cash_pending_reason"] = "未接真实支付：现金分录待渠道回调（阶段 4）"
    result["amount_minor"] = amount_minor
    return result


def reverse_credit(
    conn,
    *,
    org_id: str,
    user_id: str,
    original_id: str,
    business_id: str,
    reason: str,
    actor_type: str = "admin",
    actor_id: str,
    commit: bool = True,
) -> dict:
    """冲正：只追加一笔反向红字，绝不改原行（主文档 §2.6）。

    原行永远留在账本里；冲正行 ``kind='reversal'``、``delta`` 与原行
    相反，并用 ``source_id`` 指回原行 id。冲正本身也要记审计日志，
    由调用方在冲正后调 ``write_audit(action='reversal')``。
    余额下限为 0：冲正后余额会变负时拒绝入账（``BALANCE_FLOOR_ZERO``），
    例如已把充值消费掉之后再冲正整笔充值。
    """
    original = _fetchone(
        conn, "SELECT * FROM mt_credit_ledger WHERE id=? AND org_id=?", (original_id, org_id)
    )
    if original is None:
        raise LedgerError("REVERSAL_ORIGINAL_MISSING", f"被冲正的原流水不存在：{original_id}")
    return post_credit(
        conn,
        org_id=org_id,
        user_id=user_id,
        kind="reversal",
        delta=-int(original["delta"]),
        business_id=business_id,
        reason=reason,
        source_type="admin",
        source_id=original_id,
        commit=commit,
    )


# ---------------------------------------------------------------------------
# 现金账本（复式，写 mt_ledger_entries）
# ---------------------------------------------------------------------------


def post_cash_group(
    conn,
    *,
    org_id: str | None,
    entries: list[tuple[str, str, int]],
    business_type: str,
    business_id: str,
    provider_order_id: str | None = None,
    reason: str,
    actor_type: str = "system",
    actor_id: str = "finance-ledger",
    commit: bool = True,
) -> dict:
    """写一组复式现金分录（借贷必相等，共享一个 entry_group）。

    落点是 002_billing 已有的 ``mt_ledger_entries``（即现金总账，
    见模块 docstring 的合并决策），不是另建的表。幂等：同一幂等键
    重复提交只记一组，返回原组（``replayed=True``）。
    ``entries`` 为 ``(account_code, direction, amount_minor)``，
    ``account_code`` 取 ``mt_chart_of_accounts.code``，
    ``direction`` 为 ``debit`` / ``credit``，金额为正整数分。
    """
    if business_type not in CASH_BUSINESS_TYPES:
        raise LedgerError("CASH_BUSINESS_TYPE_INVALID", f"未知的现金业务类型：{business_type}")
    if actor_type not in ("user", "admin", "system"):
        raise LedgerError("CASH_ACTOR_INVALID", f"未知的操作人类型：{actor_type}")
    if not reason:
        raise LedgerError("CASH_REASON_REQUIRED", "现金分录必须写原因")
    if len(entries) < 2:
        raise LedgerError("CASH_GROUP_TOO_SMALL", "复式分录至少两行（借 / 贷）")
    debit_total = 0
    credit_total = 0
    for account_code, direction, amount_minor in entries:
        if direction not in ("debit", "credit"):
            raise LedgerError("CASH_DIRECTION_INVALID", f"分录方向必须是 debit/credit：{direction}")
        if not isinstance(amount_minor, int) or amount_minor <= 0:
            raise LedgerError("CASH_AMOUNT_INVALID", "现金分录金额必须是正整数分")
        if direction == "debit":
            debit_total += amount_minor
        else:
            credit_total += amount_minor
    if debit_total != credit_total:
        raise LedgerError(
            "CASH_UNBALANCED",
            f"复式借贷不相等：借方 {debit_total} 分 ≠ 贷方 {credit_total} 分，拒绝入账",
        )
    key = make_idempotency_key(business_type, business_id, provider_order_id)
    ensure_chart_of_accounts(conn, commit=False)
    try:
        existing = _fetchall(
            conn, "SELECT * FROM mt_ledger_entries WHERE idempotency_key=?", (key,)
        )
        if existing:
            entry_group = existing[0]["entry_group"]
            if commit:
                conn.commit()
            return {"replayed": True, "entry_group": entry_group, "rows": existing}
        now = now_ms()
        entry_group = new_id()
        rows: list[dict] = []
        for account_code, direction, amount_minor in entries:
            account = _fetchone(
                conn,
                "SELECT id, normal_side, balance_minor FROM mt_accounts"
                " WHERE code=? AND owner_type='platform'",
                (account_code,),
            )
            if account is None:  # pragma: no cover - ensure 已播种，理论上到不了
                raise LedgerError("CASH_ACCOUNT_MISSING", f"科目未播种：{account_code}")
            normal_side = account["normal_side"]
            # 借增贷减（资产/成本）或贷增借减（负债/收入）：
            # 与科目方向同向为 +，反向为 -。
            signed = amount_minor if direction == normal_side else -amount_minor
            balance_after = int(account["balance_minor"]) + signed
            row_id = new_id()
            conn.execute(
                "INSERT INTO mt_ledger_entries"
                "(id,entry_group,account_id,org_id,direction,amount_minor,currency,"
                " reason,source_type,source_id,idempotency_key,balance_after_minor,"
                " actor_type,actor_id,memo,created_at_ms)"
                " VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)",
                (
                    row_id,
                    entry_group,
                    account["id"],
                    org_id,
                    direction,
                    amount_minor,
                    CURRENCY,
                    reason,
                    business_type,
                    business_id,
                    key,
                    balance_after,
                    actor_type,
                    actor_id,
                    "",
                    now,
                ),
            )
            conn.execute(
                "UPDATE mt_accounts SET balance_minor=?,updated_at_ms=? WHERE id=?",
                (balance_after, now, account["id"]),
            )
            rows.append(
                _fetchone(conn, "SELECT * FROM mt_ledger_entries WHERE id=?", (row_id,)) or {}
            )
        if commit:
            conn.commit()
        return {"replayed": False, "entry_group": entry_group, "rows": rows}
    except LedgerError:
        conn.rollback()
        raise
    except sqlite3.IntegrityError:
        conn.rollback()
        existing = _fetchall(
            conn, "SELECT * FROM mt_ledger_entries WHERE idempotency_key=?", (key,)
        )
        if existing:
            return {
                "replayed": True,
                "entry_group": existing[0]["entry_group"],
                "rows": existing,
            }
        raise


# ---------------------------------------------------------------------------
# 审计日志（复用 mt_audit_log，不改结构）
# ---------------------------------------------------------------------------


def write_audit(
    conn,
    *,
    org_id: str | None,
    actor_type: str,
    actor_id: str,
    action: str,
    object_type: str,
    object_id: str,
    before: dict,
    after: dict,
    result: str = "ok",
    request_id: str | None = None,
    commit: bool = True,
) -> dict:
    """写一条审计日志（只追加；七类——实际 8 项——人工操作必须调它）。

    记谁（actor_type / actor_id）、何时（created_at_ms）、改了什么
    （object_type / object_id）、改前改后值（before_json / after_json，
    调用方须先脱敏：银行卡只传后四位、实名只传掩码）。``before`` /
    ``after`` 必须给，不许为空——缺改前改后值的审计行等于没记。
    """
    if action not in AUDIT_ACTIONS:
        raise LedgerError(
            "AUDIT_ACTION_INVALID",
            f"审计动作不在 8 类人工操作内：{action}（{', '.join(AUDIT_ACTIONS)}）",
        )
    if actor_type not in ("user", "admin", "system"):
        raise LedgerError("AUDIT_ACTOR_INVALID", f"未知的操作人类型：{actor_type}")
    if before is None or after is None:
        raise LedgerError("AUDIT_BEFORE_AFTER_REQUIRED", "审计日志必须同时给改前值与改后值")
    if not object_type or not object_id:
        raise LedgerError("AUDIT_OBJECT_REQUIRED", "审计日志必须写清改了哪个对象")
    try:
        before_json = json.dumps(before, ensure_ascii=False, sort_keys=True)
        after_json = json.dumps(after, ensure_ascii=False, sort_keys=True)
    except (TypeError, ValueError) as exc:
        raise LedgerError("AUDIT_JSON_INVALID", f"改前改后值必须是可 JSON 序列化的 dict：{exc}")
    row_id = new_id()
    now = now_ms()
    conn.execute(
        "INSERT INTO mt_audit_log"
        "(id,org_id,actor_type,actor_id,action,object_type,object_id,"
        " request_id,before_json,after_json,result,created_at_ms)"
        " VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
        (
            row_id,
            org_id,
            actor_type,
            actor_id,
            action,
            object_type,
            object_id,
            request_id or new_id(),
            before_json,
            after_json,
            result,
            now,
        ),
    )
    if commit:
        conn.commit()
    return {"id": row_id, "action": action, "object_type": object_type, "object_id": object_id}


# ---------------------------------------------------------------------------
# 对账校验（只读）
# ---------------------------------------------------------------------------


def verify_credit_balance(conn, org_id: str) -> dict:
    """对账：余额 = 流水逐行加总（数据模型 C2）。

    校验两项：① 余额表 balance == SUM(delta)；② balance_after 逐笔
    连续（从 0 起，每笔 balance_after == 上一笔 balance_after + delta）。
    任一不符即返回 ``ok=False`` 与首个断点，不抛错（供定时对账任务用）。
    无账户 / 无流水时返回 ``ok=True`` 但 ``has_rows=False``，不补 0。
    """
    account = _fetchone(
        conn, "SELECT balance FROM mt_credit_accounts WHERE org_id=?", (org_id,)
    )
    rows = _fetchall(
        conn,
        "SELECT id, delta, balance_after FROM mt_credit_ledger"
        " WHERE org_id=? ORDER BY created_at_ms, id",
        (org_id,),
    )
    if account is None and not rows:
        return {"ok": True, "has_rows": False, "balance": None, "ledger_sum": 0, "chain_ok": True}
    balance = int(account["balance"]) if account else 0
    ledger_sum = sum(int(r["delta"]) for r in rows)
    expected = 0
    first_bad = None
    for row in rows:
        expected += int(row["delta"])
        if int(row["balance_after"]) != expected:
            first_bad = row["id"]
            break
    return {
        "ok": balance == ledger_sum and first_bad is None,
        "has_rows": bool(rows),
        "balance": balance,
        "ledger_sum": ledger_sum,
        "chain_ok": first_bad is None,
        "first_bad_row": first_bad,
        "row_count": len(rows),
    }


def verify_cash_group(conn, entry_group: str) -> dict:
    """对账：同一 entry_group 下借方合计 == 贷方合计（数据模型 C3）。"""
    rows = _fetchall(
        conn, "SELECT direction, amount_minor FROM mt_ledger_entries WHERE entry_group=?",
        (entry_group,),
    )
    debit = sum(int(r["amount_minor"]) for r in rows if r["direction"] == "debit")
    credit = sum(int(r["amount_minor"]) for r in rows if r["direction"] == "credit")
    return {
        "ok": bool(rows) and debit == credit,
        "has_rows": bool(rows),
        "debit_minor": debit,
        "credit_minor": credit,
        "row_count": len(rows),
    }


def list_credit_ledger(conn, org_id: str, limit: int = 50, cursor: str | None = None) -> dict:
    """只读查积分流水（游标 ``created_at_ms:id``，与 account_api 同口径）。

    无流水返回 ``items: []``，不补 0、不编造。limit 默认 50、最大 200。
    """
    limit = max(1, min(int(limit), 200))
    if cursor:
        timestamp, _, row_id = cursor.partition(":")
        if not row_id or not timestamp.isdigit():
            raise LedgerError("CURSOR_INVALID", "分页游标无效")
        rows = _fetchall(
            conn,
            "SELECT * FROM mt_credit_ledger WHERE org_id=? AND"
            " (created_at_ms < ? OR (created_at_ms = ? AND id < ?))"
            " ORDER BY created_at_ms DESC, id DESC LIMIT ?",
            (org_id, int(timestamp), int(timestamp), row_id, limit + 1),
        )
    else:
        rows = _fetchall(
            conn,
            "SELECT * FROM mt_credit_ledger WHERE org_id=?"
            " ORDER BY created_at_ms DESC, id DESC LIMIT ?",
            (org_id, limit + 1),
        )
    has_more = len(rows) > limit
    items = rows[:limit]
    next_cursor = None
    if has_more and items:
        last = items[-1]
        next_cursor = f"{last['created_at_ms']}:{last['id']}"
    return {"items": items, "has_more": has_more, "next_cursor": next_cursor}
