#!/usr/bin/env python3
"""在显式提供的隔离 PostgreSQL 实例中验证共同迁移并清理。

这不是 RLS/生产就绪证明；完整验收还必须执行设计 09 的角色与并发清单。
"""
from __future__ import annotations

import hashlib
import os
import sys
import uuid

from .auth import AuthService
from .db import APPEND_ONLY_TABLES, SCHEMA, Database
from .payments import PaymentService, SandboxProvider

VERIFY_BUSY_TIMEOUT_MS = 30_000
LOOPBACK_IP = "127.0.0.1"
LOOPBACK_BASE_URL = "http://127.0.0.1"

EXPECTED_TABLES = {
    "mt_schema_migrations", "mt_users", "mt_orgs", "mt_memberships", "mt_sessions",
    "mt_login_rate_limits", "mt_email_tokens", "mt_email_deliveries", "mt_resources",
    "mt_resource_shares", "mt_plans", "mt_campaigns", "mt_orders", "mt_payment_events",
    "mt_entitlements", "mt_quota_balances", "mt_quota_ledger", "mt_metering_ledger", "mt_audit_log",
    "mt_device_grants", "mt_accounts", "mt_ledger_entries", "mt_coupons", "mt_coupon_redemptions",
    "mt_trials", "mt_referral_codes", "mt_referrals", "mt_feature_catalog", "mt_feature_grants",
    "mt_feature_changes", "mt_order_transitions", "mt_fulfillment_receipts", "mt_refunds",
    "mtq_deployment_actions", "mtq_calibration_baselines",
    "mtq_quality_receipts", "mtq_reuse_audit", "mtq_quality_budget_ledger",
}


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    dsn = os.environ.get("MT_POSTGRES_DSN", "")
    if not dsn:
        print("[FAIL] MT_POSTGRES_DSN 未设置；不会把缺失实例记为跳过或通过")
        return 2
    try:
        import psycopg
        from psycopg import sql
        from psycopg.conninfo import make_dsn
    except ImportError:
        print("[FAIL] 未安装 psycopg 3；请在隔离验证环境安装已核验版本")
        return 2

    schema = f"mt_verify_{uuid.uuid4().hex}"
    secret = "postgres-isolated-sandbox"
    ddl_sha256 = hashlib.sha256(SCHEMA.read_bytes()).hexdigest()
    database = None
    failed = False
    try:
        with psycopg.connect(dsn, autocommit=True) as admin:
            version = admin.execute("SHOW server_version").fetchone()[0]
            admin.execute(sql.SQL("CREATE SCHEMA {}").format(sql.Identifier(schema)))
        print(f"[PASS] 创建隔离 schema={schema} postgresql={version} ddl_sha256={ddl_sha256}")
        database = Database(make_dsn(dsn, options=f"-csearch_path={schema}"), busy_timeout_ms=VERIFY_BUSY_TIMEOUT_MS)
        database.migrate()
        database.migrate()
        print("[PASS] 共同迁移连续执行两次 exit=0")
        with database.connection() as connection:
            current = connection.execute("SELECT current_schema() AS name").fetchone()["name"]
            if current != schema:
                raise RuntimeError(f"current_schema 漂移: {current}")
            rows = connection.execute("SELECT tablename FROM pg_tables WHERE schemaname=?", (schema,)).fetchall()
            actual = {row["tablename"] for row in rows}
            if actual != EXPECTED_TABLES:
                raise RuntimeError(f"表集合不一致 missing={EXPECTED_TABLES-actual} extra={actual-EXPECTED_TABLES}")
        print(f"[PASS] 表集合={len(EXPECTED_TABLES)} current_schema={schema}")

        auth = AuthService(database, privacy_salt="postgres-verify", mail_mode="sandbox")
        identity = auth.register(
            email="pg@example.invalid", password="correct horse battery", org_name="PG Verify",
            device_name="postgres-verify", client_ip=LOOPBACK_IP, base_url=LOOPBACK_BASE_URL,
        )
        payments = PaymentService(database, sandbox_secret=secret)
        order = payments.create_order(
            user_id=identity["user"]["id"], org_id=identity["org"]["id"], plan_code="cloud_starter",
            provider="sandbox", idempotency_key="pg-smoke", base_url=LOOPBACK_BASE_URL,
        )
        headers, body = SandboxProvider(secret).callback(order, "pg-paid", "paid")
        paid = payments.process_callback("sandbox", headers, body)
        if paid["order"]["status"] != "paid":
            raise RuntimeError("沙箱订单未 paid")
        with database.connection() as connection:
            grants = connection.execute("SELECT COUNT(*) AS count FROM mt_quota_ledger").fetchone()["count"]
            if grants != 2:
                raise RuntimeError(f"授权流水不是两条: {grants}")
            connection.execute("SET enable_seqscan=off")
            plan_rows = connection.execute(
                "EXPLAIN SELECT * FROM mt_resources WHERE owner_org_id=? AND kind=? AND scope=?",
                (identity["org"]["id"], "asset", "tenant"),
            ).fetchall()
            plan_text = "\n".join(next(iter(row.values())) for row in plan_rows)
            if "idx_mt_resources_owner" not in plan_text:
                raise RuntimeError(f"代表性查询未使用目标索引: {plan_text}")
        print("[PASS] 沙箱 paid→权益→双额度到账；EXPLAIN 命中 idx_mt_resources_owner（非性能实测）")

        try:
            with database.transaction() as connection:
                connection.execute("UPDATE mt_quota_ledger SET delta=0")
        except Exception as exc:
            if "append-only" not in str(exc):
                raise
        else:
            raise RuntimeError("append-only 触发器未拒绝 UPDATE")
        print(f"[PASS] append-only 触发器覆盖={','.join(APPEND_ONLY_TABLES)}")
    except Exception as exc:
        print(f"[FAIL] {type(exc).__name__}: {exc}")
        failed = True
    finally:
        if database is not None:
            database.close()
        try:
            with psycopg.connect(dsn, autocommit=True) as admin:
                admin.execute(sql.SQL("DROP SCHEMA IF EXISTS {} CASCADE").format(sql.Identifier(schema)))
                remaining = admin.execute("SELECT COUNT(*) FROM pg_namespace WHERE nspname=?", (schema,)).fetchone()[0]
                if remaining != 0:
                    raise RuntimeError(f"schema 清理失败 remaining={remaining}")
            print(f"[PASS] 清理 schema pg_namespace=0 name={schema}")
        except Exception as exc:
            print(f"[FAIL] 清理失败 {type(exc).__name__}: {exc}")
            failed = True
    if failed:
        return 1
    print("POSTGRES_MIGRATION_SMOKE PASS（不含 RLS、全并发与生产性能宣称）")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
