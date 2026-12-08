#!/usr/bin/env python3
"""大管家骨架自检脚本（纯标准库，``python3 selfcheck.py`` 可跑）。

覆盖：导入无循环依赖、注册表读写、降级链决策、记忆三层读写、
行为日志哈希链校验、任务单校验、抖音状态机流转。
不发任何网络请求、不读真实密钥、不碰计费与账本代码。
任一检查失败即退出码非零并打印失败项。
"""

from __future__ import annotations

import os
import sys
import tempfile
from datetime import datetime

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import guardian  # noqa: F401,E402
from guardian import agents, audit, douyin, fallback, memory as mem  # noqa: E402
from guardian import orchestrator, probe, registry, review, tools  # noqa: E402
from guardian.adapters import (AnthropicAdapter, GeminiAdapter,  # noqa: E402
                               OpenAICompatibleAdapter, adapter_for)
from guardian.contract import CapabilityNeed, ModelRequest, Protocol  # noqa: E402

FAILURES: list[str] = []
PASSES: list[str] = []


def check(name: str, cond: bool, detail: str = "") -> None:
    if cond:
        PASSES.append(name)
        print(f"  PASS {name}")
    else:
        FAILURES.append(name)
        print(f"  FAIL {name} {detail}")


def main() -> int:
    print("== 1. 导入（无循环依赖） ==")
    try:
        check("import-all", True)
        check("agents-count-9", len(agents.AGENTS) == 9,
              f"got {len(agents.AGENTS)}")
    except Exception as exc:  # noqa: BLE001
        check("import-all", False, repr(exc))
        print(f"\n自检失败：{len(FAILURES)} 项")
        return 1

    print("== 2. 注册表读写 ==")
    reg = registry.ModelRegistry()
    reg.add_provider(registry.ProviderRecord(
        id="deepseek", display_name="DeepSeek", protocol=Protocol.OPENAI_COMPATIBLE,
        base_url="https://api.deepseek.com/v1",
        credential_ref="vault://guardian/providers/deepseek/api-key"))
    model = registry.ModelRecord.unknown_capabilities(
        id="deepseek-flash", provider_id="deepseek",
        model_name="deepseek-chat")
    reg.add_model(model)
    reg.set_group(registry.ModelGroup(role="general", model_id="deepseek-flash"))
    check("registry-model-for-role",
          reg.model_for_role("general") is model)
    check("registry-unknown-capability-default",
          model.capabilities.flags.tool_use is None)
    check("registry-check-needs-unknown-fails",
          reg.check_call("deepseek-flash", CapabilityNeed(tool_use=True)) == ["tool_use"])
    check("registry-stale-unprobed", "deepseek-flash" in reg.stale_models())
    check("registry-mask",
          registry.mask_credential_ref("vault://guardian/providers/deepseek/api-key").startswith("••••"))
    check("registry-mask-rejects-plaintext",
          registry.mask_credential_ref("sk-abc123") ==
          "<invalid: expected credential reference>")
    change = reg.record_change(changed_by="noah", summary="新增 deepseek-flash",
                               probe_result="not_run")
    check("registry-versioned-change", change.version == 1 and reg.version == 1)
    check("registry-guess-provider",
          registry.guess_provider_id("deepseek-chat") == "deepseek")
    check("registry-guess-fallback-ollama",
          registry.guess_provider_id("some-unknown-model-xyz") == "ollama")

    print("== 3. 适配器（OpenAI 完整 / Anthropic·Gemini 未实现） ==")
    provider = reg.providers["deepseek"]
    adapter = adapter_for(provider, model)
    check("adapter-openai-selected", isinstance(adapter, OpenAICompatibleAdapter))
    body = adapter.build_request_body(ModelRequest(
        messages=[{"role": "user", "content": "hi"}], needs=CapabilityNeed(json_mode=True)))
    check("adapter-openai-body",
          body["model"] == "deepseek-chat"
          and body["response_format"] == {"type": "json_object"})
    parsed = adapter.parse_response_body({
        "choices": [{"message": {"content": "ok", "tool_calls": []},
                     "finish_reason": "stop"}],
        "usage": {"prompt_tokens": 10, "completion_tokens": 5}})
    check("adapter-openai-parse",
          parsed.text == "ok" and parsed.usage.input_tokens == 10
          and not parsed.is_empty_completion)
    check("adapter-openai-empty-is-failure",
          adapter.parse_response_body(
              {"choices": [{"message": {"content": "  "}, "finish_reason": "stop"}],
               "usage": {}}).is_empty_completion)
    for cls in (AnthropicAdapter, GeminiAdapter):
        try:
            cls(provider, model).build_request_body(
                ModelRequest(messages=[]))
            check(f"adapter-{cls.__name__}-not-implemented", False, "未抛错")
        except Exception as exc:  # noqa: BLE001
            check(f"adapter-{cls.__name__}-not-implemented",
                  "未实现，待接入" in str(exc), str(exc))

    print("== 4. 降级链决策 ==")
    chain = fallback.FallbackChain(
        task_type="general",
        model_ids=("main-model", "backup-model", "byok:local-model"))
    d = fallback.decide_next(chain, "main-model", fallback.FailureKind.RATE_LIMITED, 1)
    check("fallback-retry-429", d.action == "retry" and d.retry_after_s > 0)
    d = fallback.decide_next(chain, "main-model", fallback.FailureKind.SERVER_ERROR, 3)
    check("fallback-next-after-retries",
          d.action == "next" and d.next_model_id == "backup-model")
    d = fallback.decide_next(chain, "backup-model", fallback.FailureKind.TIMEOUT, 3)
    check("fallback-next-to-byok",
          d.action == "next" and d.next_model_id == "byok:local-model")
    d = fallback.decide_next(chain, "byok:local-model", fallback.FailureKind.EMPTY_COMPLETION, 3)
    check("fallback-honest-failure-at-end", d.action == "fail")
    d = fallback.decide_next(chain, "main-model", fallback.FailureKind.REFUSAL, 1)
    check("fallback-refusal-no-retry",
          d.action == "fail" and "不换模型重试" in d.reason)
    check("fallback-byok-target",
          fallback.byok_fallback_target(chain) == "byok:local-model")
    msg = fallback.honest_failure_message(
        chain, [("main-model", fallback.FailureKind.SERVER_ERROR)])
    check("fallback-honest-message", "未伪造" in msg and "Noah" in msg)
    tracker = fallback.FallbackTracker(chain=chain, cool_down_threshold=2)
    tracker.record_failure("main-model")
    tracker.record_failure("main-model")
    check("fallback-cooldown", "main-model" in tracker.cooled_down)

    print("== 5. 一键探测（未配置 → 未配置，不发请求） ==")
    # 已填配置但能力快照从未同步：能力核对 FAIL（标“未核实”），整体 FAIL。
    report = probe.probe_configuration(reg, "deepseek-flash")
    cap = [i for i in report.items if i.name == "capability_check"]
    check("probe-stale-capability-fails",
          report.overall == probe.ProbeStatus.FAIL
          and cap and cap[0].status == probe.ProbeStatus.FAIL)
    # 真未配置（无 base_url、无凭证引用）：整体 NOT_CONFIGURED，不发请求。
    reg.add_provider(registry.ProviderRecord(
        id="empty", display_name="未配置厂商",
        protocol=Protocol.OPENAI_COMPATIBLE, base_url="", credential_ref=""))
    reg.add_model(registry.ModelRecord.unknown_capabilities(
        id="empty-model", provider_id="empty", model_name="x"))
    report_unconf = probe.probe_configuration(reg, "empty-model")
    check("probe-unconfigured-model",
          report_unconf.overall == probe.ProbeStatus.NOT_CONFIGURED
          and all(i.status == probe.ProbeStatus.NOT_CONFIGURED
                  for i in report_unconf.items))
    report2 = probe.probe_configuration(reg, "no-such-model")
    check("probe-unknown-model-not-configured",
          report2.overall == probe.ProbeStatus.NOT_CONFIGURED)

    print("== 6. 记忆三层读写 ==")
    with tempfile.TemporaryDirectory() as tmp:
        store = mem.MemoryStore(os.path.join(tmp, "memory.db"))
        tid = store.write_trajectory(run_id="run-1", agent="agent-finance",
                                     kind="reconcile",
                                     content="昨日对账无差异", importance=0.8)
        check("memory-trajectory-write", tid > 0)
        fid = store.write_fact(content="Noah 偏好中文沟通",
                               source="MEMORY.md", importance=0.9)
        check("memory-fact-write", fid > 0)
        fid2 = store.write_fact(content="Noah 偏好英文沟通",
                                source="MEMORY.md", importance=0.9)
        store.invalidate_fact(fid, superseded_by=fid2)
        old = store.get_fact(fid)
        check("memory-fact-invalidate-not-delete",
              old is not None and not old.is_valid
              and old.superseded_by == fid2)
        check("memory-fact-valid-only",
              all(f.is_valid for f in store.list_facts(valid_only=True)))
        hits = mem.retrieve(store, "Noah 偏好沟通")
        check("memory-retrieve-with-source",
              bool(hits) and all("source" in h for h in hits))
        check("memory-retrieve-empty-query",
              mem.retrieve(store, "不存在的量子纠缠偏好") is not None)
        clog = mem.compact_daily(store, approved_by="noah",
                                 verbatim_items=["宽限 −50 积分是管控红线"],
                                 droppable_items=["一次被否决的排期方案"])
        check("memory-compaction-logged", clog > 0)
        check("memory-trajectory-verbatim-kept",
              any("宽限" in t.content for t in store.list_trajectory(limit=10)))
        store.close()

    print("== 7. 行为日志哈希链 ==")
    with tempfile.TemporaryDirectory() as tmp:
        log = audit.AuditLog(os.path.join(tmp, "audit.db"))
        log.append(run_id="run-1", actor="supervisor", action="dispatch",
                   target="agent-finance", result="success", task_id="ts-1")
        log.append(run_id="run-1", actor="agent-risk", action="freeze",
                   target="skill-1", result="denied",
                   reason_code="needs_noah_approval", task_id="ts-2")
        log.append(run_id="run-1", actor="supervisor", action="call-model",
                   target="sk-abc123-should-be-redacted", result="success")
        ok, broken = log.verify()
        check("audit-hash-chain-ok", ok and broken is None)
        events = log.list()
        check("audit-denied-recorded",
              any(e.result == "denied" for e in events))
        check("audit-no-secret-in-log",
              all("sk-abc123" not in e.target for e in events))
        # 篡改一条 → 校验必须断裂。
        log.conn.execute("UPDATE audit_log SET result='success' WHERE id=2")
        log.conn.commit()
        ok2, broken2 = log.verify()
        check("audit-tamper-detected", (not ok2) and broken2 == 2)
        log.close()

    print("== 8. 任务单校验 / 监督者 / 工件锁 / 收据 ==")
    sup = orchestrator.Supervisor()
    sheet = sup.create_task_sheet(
        goal="核对昨日订单—渠道账单—银行到账三方勾稽，输出差异清单",
        output_format="结论（一句话）+ 关键证据 + 置信 / 完整度自述 + 未完成项清单",
        tools_and_sources="可用：对账读接口（只读）；不得：支付通道写接口",
        boundary="只核对、不处置；差异超过阈值时不自行冻结，只标记并升级",
        assignee="agent-finance", artifact="reconcile-2026-11-29")
    check("task-sheet-valid", validate_missing(sheet) == [])
    bad = orchestrator.TaskSheet(id="ts-x", goal="", output_format="x",
                                 tools_and_sources="x", boundary="x",
                                 assignee="agent-finance")
    check("task-sheet-missing-goal",
          "goal（目标）" in orchestrator.validate_task_sheet(bad))
    check("artifact-lock-first", sup.dispatch(sheet) is True)
    check("artifact-lock-second-blocked", sup.dispatch(sheet) is False)
    sup.lock.release("reconcile-2026-11-29", sheet.id)
    check("artifact-lock-release", sup.dispatch(sheet) is True)
    result_ok = orchestrator.TaskResult(
        task_sheet_id=sheet.id, conclusion="无差异",
        evidence=["订单 3 笔与渠道账单一致"],
        confidence_statement="完整：三方均已核对")
    check("supervisor-verify-evidence",
          sup.verify_against_evidence(result_ok)[0] is True)
    result_bad = orchestrator.TaskResult(
        task_sheet_id=sheet.id, conclusion="大概没问题", evidence=[],
        confidence_statement="不完整")
    check("supervisor-reject-no-evidence",
          sup.verify_against_evidence(result_bad)[0] is False)
    summary = sup.summarize([result_ok, result_bad])
    check("supervisor-summarize-missing-flagged",
          summary["missing"] == [sheet.id] and summary["completed"] == 1)
    check("graded-decision-ask",
          orchestrator.graded_decision(missing_info=True, in_scope=True,
                                       can_continue=True) == orchestrator.Decision.ASK)
    check("graded-decision-stop",
          orchestrator.graded_decision(missing_info=False, in_scope=True,
                                       can_continue=False) == orchestrator.Decision.STOP)
    receipt = orchestrator.Receipt(id="rc-1", task_sheet_id=sheet.id,
                                   run_id="run-1", what_was_done="对账",
                                   result="无差异", evidence=["订单 3 笔"],
                                   credits_spent=12)
    sup.write_receipt(receipt)
    check("receipt-resume", sup.resume_from_receipts() == [sheet.id])

    print("== 9. 工具与技能注册表 ==")
    treg = tools.ToolRegistry()
    treg.register(tools.ToolRecord(
        name="reconcile-read", purpose="只读对账",
        when_to_use="每日 09:00 对账时", when_not_to_use="任何写操作时",
        input_schema={"required": ["date"], "ranges": {}},
        output_schema={"type": "object"},
        risk=tools.RiskTier.READ_ONLY, posture=tools.Posture.IN_COMMAND,
        allowed_callers=("agent-finance",)))
    ok_call, _ = treg.check_call(tools.ToolCallRequest(
        caller="agent-finance", tool_name="reconcile-read",
        arguments={"date": "2026-11-29"}))
    check("tool-check-allowed", ok_call)
    ok_call2, _ = treg.check_call(tools.ToolCallRequest(
        caller="agent-opinion", tool_name="reconcile-read",
        arguments={"date": "2026-11-29"}))
    check("tool-check-denied-by-default", not ok_call2)
    sreg = tools.SkillRegistry()
    sreg.register(tools.SkillRecord(
        name="daily-patrol", description="每日巡检：召回记忆后拆任务派发汇总",
        path="skills/daily-patrol", not_applicable_when="非巡检类任务",
        verification_rule="20 条真实任务样本回归通过",
        success_traces=["trace-1", "trace-2"]))
    promo = tools.check_promotion_thresholds(sreg.get("daily-patrol"))
    check("skill-promotion-three-gates", promo.passed)
    sreg.register(tools.SkillRecord(
        name="ark-direction", description="方舟方向制定",
        path="skills/ark-direction"))
    bridge = tools.ArkSkillBridge(sreg)
    call = bridge.build_pack_call("ark-direction", task_sheet_id="ts-1",
                                  arguments={})
    check("ark-bridge-interface-only",
          call["status"] == "not_executed" and call["entry"] == "packs.execute")

    print("== 10. 自我反省（无模型 → 待模型配置） ==")
    with tempfile.TemporaryDirectory() as tmp:
        log = audit.AuditLog(os.path.join(tmp, "audit.db"))
        log.append(run_id="run-1", actor="agent-risk", action="freeze",
                   target="skill-1", result="denied")
        report = review.generate_review_report(
            log, [review.ReviewInput(
                level="task", what_happened="一次限流误判",
                objective_signals=["工具报错：速率规则误触发"],
                attribution="rule", route_to="change_rule")],
            model_configured=False, period="2026-11-30")
        check("review-no-model-flag",
              report.model_status == "待模型配置"
              and "待模型配置" in report.markdown)
        check("review-attribution-kept", report.attribution == "rule")
        log.close()

    print("== 11. 抖音状态机 ==")
    oauth = douyin.DouyinOAuthStateMachine()
    check("douyin-oauth-initial-unauthorized",
          oauth.state == douyin.OAuthState.UNAUTHORIZED)
    oauth.authorize(scopes=("video.list",))
    check("douyin-oauth-authorized",
          oauth.state == douyin.OAuthState.AUTHORIZED)
    for _ in range(douyin.MAX_REFRESH_COUNT):
        oauth.refresh()
    check("douyin-oauth-max-refresh-5",
          oauth.refresh() is False
          and oauth.state == douyin.OAuthState.EXPIRED)
    oauth2 = douyin.DouyinOAuthStateMachine()
    oauth2.authorize(scopes=("video.list",))
    oauth2.revoke()
    check("douyin-oauth-revoked", oauth2.state == douyin.OAuthState.REVOKED)
    sm = douyin.DouyinPublishStateMachine()
    sm.create(douyin.PublishItem(id="v-1", title="测试视频"))
    sm.transition("v-1", douyin.PublishState.PENDING_REVIEW)
    sm.transition("v-1", douyin.PublishState.APPROVED)
    sm.hand_off("v-1", share_id="share-123")
    check("douyin-handoff-awaits-user",
          sm.items["v-1"].state == douyin.PublishState.AWAITING_USER_CONFIRM)
    try:
        sm.transition("v-1", douyin.PublishState.REVIEWED)
        check("douyin-illegal-transition-blocked", False, "未抛错")
    except ValueError:
        check("douyin-illegal-transition-blocked", True)
    sm.transition("v-1", douyin.PublishState.PUBLISHED)
    sm.transition("v-1", douyin.PublishState.DATA_COLLECTED)
    sm.transition("v-1", douyin.PublishState.REVIEWED)
    check("douyin-full-flow",
          sm.items["v-1"].state == douyin.PublishState.REVIEWED)
    spec = douyin.validate_publish_spec(
        media_type="video", size_bytes=5 * 1024**3, duration_s=900,
        fmt="mp4", has_brand_watermark=True, title="x")
    check("douyin-spec-rejects-oversize", not spec.ok and len(spec.problems) >= 2)
    spec_ok = douyin.validate_publish_spec(
        media_type="video", size_bytes=100 * 1024**2, duration_s=60,
        fmt="mp4", has_brand_watermark=False, title="x")
    check("douyin-spec-ok", spec_ok.ok)
    data = douyin.collect_video_data(item_id="v-1")
    check("douyin-analytics-placeholder",
          data["status"] == "not_connected" and data["metrics"] is None)
    check("douyin-no-video-create",
          not hasattr(douyin, "video_create")
          and "video_create" not in dir(douyin))

    print("== 12. 阶段 3（P6）：发布准备包 / 递交段 / 回查 / 回收两时间点 / 周复盘 ==")
    # 准备包：规格不合规直接拒，不进发布队列。
    try:
        douyin.build_prepare_package(item_id="v-9", title="x", media_type="video",
                                     size_bytes=5 * 1024**3, duration_s=900,
                                     fmt="mp4")
        check("p6-prepare-rejects-oversize", False, "未抛错")
    except ValueError:
        check("p6-prepare-rejects-oversize", True)
    pkg = douyin.build_prepare_package(
        item_id="v-9", title="山顶小屋", topics=("雏菊",),
        media_type="video", size_bytes=100 * 1024**2, duration_s=60, fmt="mp4",
        publish_at="2999-01-01T00:00:00+00:00")
    check("p6-prepare-package-defaults",
          pkg.topics_on is True and pkg.poi_on is False
          and pkg.mini_program_on is False and pkg.spec.ok)
    try:
        douyin.build_prepare_package(item_id="v-9", title="x", media_type="video",
                                     size_bytes=100, duration_s=60, fmt="mp4",
                                     publish_at="2020-01-01T00:00:00+00:00")
        check("p6-prepare-rejects-past-schedule", False, "未抛错")
    except ValueError:
        check("p6-prepare-rejects-past-schedule", True)
    # 禁止清单：注册表里不得出现 video.create / 模拟操作 / 非官方接口。
    try:
        douyin.assert_no_forbidden_tools(["reconcile-read", "video.create"])
        check("p6-forbidden-video-create-blocked", False, "未抛错")
    except ValueError:
        check("p6-forbidden-video-create-blocked", True)
    check("p6-forbidden-clean-list-ok",
          douyin.assert_no_forbidden_tools(["reconcile-read"]) is None)
    # 递交段：无审批卡片 / 非 Noah 批准 / 未授权 → 全部拒绝。
    sm3 = douyin.DouyinPublishStateMachine()
    sm3.create(douyin.PublishItem(id="v-3", title="递交测试"))
    sm3.transition("v-3", douyin.PublishState.PENDING_REVIEW)
    sm3.transition("v-3", douyin.PublishState.APPROVED)
    oauth3 = douyin.DouyinOAuthStateMachine()
    try:
        douyin.request_handoff(sm3, oauth3, "v-3",
                               channel=douyin.HandoffChannel.SHARE_SDK_H5,
                               approval_card_id="card-1", approved_by="noah",
                               share_id="share-9")
        check("p6-handoff-refused-unauthorized", False, "未抛错")
    except ValueError as exc:
        check("p6-handoff-refused-unauthorized", "待授权" in str(exc), str(exc))
    oauth3.authorize(scopes=("video.list",))
    try:
        douyin.request_handoff(sm3, oauth3, "v-3",
                               channel=douyin.HandoffChannel.SHARE_SDK_H5,
                               approval_card_id="", approved_by="noah",
                               share_id="share-9")
        check("p6-handoff-refused-no-card", False, "未抛错")
    except ValueError:
        check("p6-handoff-refused-no-card", True)
    try:
        douyin.request_handoff(sm3, oauth3, "v-3",
                               channel=douyin.HandoffChannel.SHARE_SDK_H5,
                               approval_card_id="card-1", approved_by="someone",
                               share_id="share-9")
        check("p6-handoff-refused-non-noah", False, "未抛错")
    except ValueError:
        check("p6-handoff-refused-non-noah", True)
    rec = douyin.request_handoff(
        sm3, oauth3, "v-3", channel=douyin.HandoffChannel.SHARE_SDK_H5,
        approval_card_id="card-1", approved_by="noah", share_id="share-9")
    check("p6-handoff-awaits-user",
          sm3.items["v-3"].state == douyin.PublishState.AWAITING_USER_CONFIRM
          and rec.share_id == "share-9" and rec.approval_card_id == "card-1")
    # Webhooks 确认：share_id 对不上不认；对上才变“已发布”。
    try:
        douyin.confirm_published_from_webhook(sm3, item_id="v-3",
                                              share_id="wrong-share")
        check("p6-webhook-share-mismatch-blocked", False, "未抛错")
    except ValueError:
        check("p6-webhook-share-mismatch-blocked", True)
    douyin.confirm_published_from_webhook(sm3, item_id="v-3", share_id="share-9")
    check("p6-webhook-confirms-published",
          sm3.items["v-3"].state == douyin.PublishState.PUBLISHED)
    # 回查：未确认 → 告警且不显示为“已发布”；卡在审核 → 审核中 + 告警。
    sm4 = douyin.DouyinPublishStateMachine()
    sm4.create(douyin.PublishItem(id="v-4", title="回查测试"))
    sm4.transition("v-4", douyin.PublishState.PENDING_REVIEW)
    sm4.transition("v-4", douyin.PublishState.APPROVED)
    oauth4 = douyin.DouyinOAuthStateMachine()
    oauth4.authorize(scopes=("video.list",))
    douyin.request_handoff(sm4, oauth4, "v-4",
                           channel=douyin.HandoffChannel.CREATOR_CENTER_MANUAL,
                           approval_card_id="card-2", approved_by="noah")
    res = douyin.recheck(sm4, "v-4", confirmed_published=False)
    check("p6-recheck-unconfirmed-alerts",
          res["alert"] is not None
          and sm4.items["v-4"].state == douyin.PublishState.AWAITING_USER_CONFIRM)
    res2 = douyin.recheck(sm4, "v-4", confirmed_published=False, under_review=True)
    check("p6-recheck-under-review",
          res2["alert"] is not None
          and sm4.items["v-4"].state == douyin.PublishState.UNDER_REVIEW)
    # 回收两时间点：非法时间点拒；未接通不编数字；自身中位数比不跨账号。
    try:
        douyin.collect_video_data_at(item_id="v-3", timepoint="day99")
        check("p6-collect-bad-timepoint-blocked", False, "未抛错")
    except ValueError:
        check("p6-collect-bad-timepoint-blocked", True)
    data7 = douyin.collect_video_data_at(item_id="v-3", timepoint="day7")
    check("p6-collect-day7-not-connected",
          data7["status"] == "not_connected" and data7["metrics"] is None
          and data7["timepoint"] == "day7")
    cmp_res = douyin.compare_to_own_median(
        {"plays": 200, "likes": 20, "comments": 5, "shares": 10},
        {"plays": 100, "likes": 10, "comments": 10, "shares": 5})
    check("p6-compare-own-median",
          cmp_res["ratios"]["plays"] == 2.0 and cmp_res["above_median_count"] == 3)
    wr = douyin.weekly_review(
        [{"item_id": "v-3", "metrics": {"plays": 50, "likes": 5, "comments": 2,
                                        "shares": 1}}],
        own_median={"plays": 100, "likes": 10, "comments": 10, "shares": 5})
    check("p6-weekly-review-one-variable",
          wr["archived"] is True and "唯一改动变量" in wr["one_variable_change"])
    check("p6-weekly-review-no-data",
          douyin.weekly_review([], own_median={})["archived"] is False)

    print("== 13a. 阶段 4 第 1 批（P6）：日常运营、数媒运营 ==")
    from guardian import subagents  # noqa: E402
    check("p6-batches-1-4",
          subagents.batch_agents(1) == ("agent-daily-ops", "agent-media-ops")
          and subagents.batch_agents(2) == ("agent-opinion", "agent-risk")
          and subagents.batch_agents(3) == ("agent-eco", "agent-user")
          and subagents.batch_agents(4) == ("agent-finance", "agent-platform",
                                            "agent-security"))
    check("p6-batch-of-finance", subagents.batch_of("agent-finance") == 4)
    try:
        subagents.batch_agents(5)
        check("p6-batch-unknown-blocked", False, "未抛错")
    except ValueError:
        check("p6-batch-unknown-blocked", True)
    # 第 1 批工具 allow-list：逐项放行、默认谁都不能调、禁止清单过检。
    treg4 = tools.ToolRegistry()
    names1 = subagents.register_batch_tools(treg4, 1)
    check("p6-batch1-tools-registered",
          set(names1) == {"content-library-read", "schedule-read-write-reversible",
                          "analytics-read", "review-feed-read", "reply-draft-write",
                          "local-spec-check", "share-handoff", "video-data-read",
                          "publish-state-write"})
    ok_call, _ = treg4.check_call(tools.ToolCallRequest(
        caller="agent-media-ops", tool_name="share-handoff", arguments={}))
    check("p6-allow-list-owner-only", ok_call)
    ok_call2, _ = treg4.check_call(tools.ToolCallRequest(
        caller="agent-daily-ops", tool_name="share-handoff", arguments={}))
    check("p6-allow-list-other-denied", not ok_call2)
    # share-handoff 是对外动作：风险档 EXTERNAL，姿态 IN_THE_LOOP。
    rec = treg4.get("share-handoff")
    check("p6-share-handoff-risk-posture",
          rec is not None and rec.risk == tools.RiskTier.EXTERNAL_OR_MONEY
          and rec.posture == tools.Posture.IN_THE_LOOP)
    # 任务单模板：四要素齐全；缺要素不得派发。
    sup4 = orchestrator.Supervisor()
    sheet4 = subagents.build_agent_task_sheet(
        sup4, "agent-media-ops",
        goal="为一条已批准视频生成发布准备包并递交",
        output_format="发布准备包 + 递交记录（share_id、递交时间）",
        boundary="只准备与递交；点发布永远是 Noah 在抖音内亲自做")
    check("p6-agent-task-sheet-valid",
          orchestrator.validate_task_sheet(sheet4) == []
          and "video.create" in sheet4.tools_and_sources)
    # 影子跑 → 启用：kill-switch 未验证不能启用；无观察记录不能启用；非 Noah 不能批。
    rt = subagents.SubagentRuntime()
    check("p6-runtime-default-disabled",
          rt.state("agent-daily-ops").status == subagents.AgentStatus.DISABLED)
    rt.activate_shadow("agent-daily-ops", run_id="run-shadow-1")
    check("p6-shadow-start",
          rt.state("agent-daily-ops").status == subagents.AgentStatus.SHADOW)
    try:
        rt.promote_from_shadow("agent-daily-ops", approved_by="noah")
        check("p6-promote-blocked-no-killswitch", False, "未抛错")
    except ValueError:
        check("p6-promote-blocked-no-killswitch", True)
    rt.verify_kill_switch("agent-daily-ops", drill_note="停用开关演练一次")
    try:
        rt.promote_from_shadow("agent-daily-ops", approved_by="noah")
        check("p6-promote-blocked-no-observation", False, "未抛错")
    except ValueError:
        check("p6-promote-blocked-no-observation", True)
    rt.record_shadow_observation("agent-daily-ops", "影子跑观察：排期 1 条，无写操作")
    try:
        rt.promote_from_shadow("agent-daily-ops", approved_by="someone")
        check("p6-promote-blocked-non-noah", False, "未抛错")
    except ValueError:
        check("p6-promote-blocked-non-noah", True)
    rt.promote_from_shadow("agent-daily-ops", approved_by="noah")
    check("p6-promote-ok",
          rt.state("agent-daily-ops").status == subagents.AgentStatus.RUNNING
          and rt.state("agent-daily-ops").kill_switch_verified)

    print("== 13b. 阶段 4 第 2 批（P6）：舆情监督、风险控制 ==")
    # 按批上线：只做到影子跑；失败隔离：失败的不拖垮全局。
    rt2 = subagents.SubagentRuntime()
    treg_b2 = tools.ToolRegistry()
    names2 = subagents.register_batch_tools(treg_b2, 2)
    check("p6-batch2-tools-registered",
          set(names2) == {"keyword-search-read", "google-alerts-read",
                          "onsite-sentiment-read", "sentiment-triage",
                          "signal-read", "report-classify-dedupe",
                          "rate-limit-execute-g2-below"})
    with tempfile.TemporaryDirectory() as tmp:
        log2 = audit.AuditLog(os.path.join(tmp, "audit.db"))
        rep = subagents.activate_batch(2, runtime=rt2, registry=treg_b2,
                                       run_id="run-b2", audit_log=log2)
        check("p6-activate-batch2-shadow",
              rep["reports"]["agent-opinion"]["status"] == "shadow"
              and rep["reports"]["agent-risk"]["status"] == "shadow")
        iso = rt2.record_failure("agent-opinion", task_sheet_id="ts-op-1",
                                 reason="舆情源不可用", run_id="run-b2",
                                 audit_log=log2)
        check("p6-failure-isolation",
              rt2.state("agent-opinion").status == subagents.AgentStatus.FAILED
              and iso["missing_flagged"] == ["ts-op-1"]
              and iso["unaffected_agents"] == ["agent-risk"]
              and iso["escalate_to"] == "noah")
        ok2, _ = log2.verify()
        check("p6-failure-audited", ok2)
        log2.close()
    # 叫停与接管是两个按钮，不是同一个。
    rt.pause("agent-daily-ops")
    check("p6-pause", rt.state("agent-daily-ops").status == subagents.AgentStatus.PAUSED)
    rt.takeover("agent-daily-ops")
    check("p6-takeover", rt.state("agent-daily-ops").status == subagents.AgentStatus.TAKEOVER)

    print("== 13c. 阶段 4 第 3 批（P6）：生态维护、用户管理 ==")
    treg_b3 = tools.ToolRegistry()
    names3 = subagents.register_batch_tools(treg_b3, 3)
    check("p6-batch3-tools-registered",
          set(names3) == {"l1-scan-execute", "trust-score-compute", "review-read",
                          "remix-chain-read", "user-read", "penalty-record-read",
                          "feedback-read", "authorization-list-read"})
    # L1 扫描是可逆写 + in command；用户读是只读（敏感字段脱敏后读）。
    l1 = treg_b3.get("l1-scan-execute")
    check("p6-l1-scan-risk-posture",
          l1 is not None and l1.risk == tools.RiskTier.REVERSIBLE_WRITE
          and l1.posture == tools.Posture.IN_COMMAND)
    rows3 = rt.roster()
    eco_row = [r for r in rows3 if r["id"] == "agent-eco"][0]
    check("p6-roster-batch3",
          eco_row["batch"] == 3 and eco_row["cost"] == "未接通"
          and "l1-scan-execute" in eco_row["tools"])

    print("== 13d. 阶段 4 第 4 批（P6）：财务核算、平台运维、安全守护 ==")
    treg_all = tools.ToolRegistry()
    all_names = subagents.register_all_tools(treg_all)
    # 2026-11-30 闭环审计修正：36 是旧数——agent-security 早已列出
    # strix-pentest（agents.py），只是 _TOOL_SPECS 缺规格导致注册在
    # 此前抛错、自检跑不到头；补规格后实注 37 项。数字随放行规格增减，
    # 本断言只防静默漏注册，不钉死“只能 36”。
    check("p6-all-tools-37",
          len(all_names) == 37, f"got {len(all_names)}")
    check("p6-all-tools-no-forbidden",
          subagents.assert_no_forbidden_tools is not None
          and douyin.assert_no_forbidden_tools(treg_all.names()) is None)
    # 第 4 批工具：部署执行是破坏性 + in the loop（须 Noah 批后执行）。
    dep = treg_all.get("deploy-execute-after-approval")
    check("p6-deploy-risk-posture",
          dep is not None and dep.risk == tools.RiskTier.DESTRUCTIVE
          and dep.posture == tools.Posture.IN_THE_LOOP)
    rows = rt.roster()
    row = [r for r in rows if r["id"] == "agent-daily-ops"][0]
    check("p6-roster-fields",
          len(rows) == 9 and row["batch"] == 1 and row["cost"] == "未接通"
          and row["kill_switch_verified"] is True
          and "share-handoff" in [r for r in rows if r["id"] == "agent-media-ops"][0]["tools"])
    fin_row = [r for r in rows if r["id"] == "agent-finance"][0]
    check("p6-roster-batch4",
          fin_row["batch"] == 4
          and fin_row["highest_risk_action"] == "发钱、退款、改分成比例")

    print("== 14. 阶段 5（P6）：安全运维闭环 + 复盘沉淀 ==")
    from guardian import security_ops  # noqa: E402
    # 轻量 SOC：新规则只记日志；基线不足 7 天不得转 ENFORCE。
    soc = security_ops.SocLite()
    soc.add_rule(security_ops.SocRule(name="burst-installs",
                                      description="同一设备短时间批量安装"))
    obs = soc.evaluate("burst-installs", "同一设备 10 分钟安装 20 次")
    check("p6-soc-log-only", obs.mode_at_hit == security_ops.SocRuleMode.LOG_ONLY)
    try:
        soc.promote_rule("burst-installs", threshold=">30 次/10 分钟",
                         baseline_days=3)
        check("p6-soc-promote-blocked-short-baseline", False, "未抛错")
    except ValueError:
        check("p6-soc-promote-blocked-short-baseline", True)
    soc.promote_rule("burst-installs", threshold=">30 次/10 分钟", baseline_days = 10)
    check("p6-soc-promote-ok",
          soc.rules["burst-installs"].mode == security_ops.SocRuleMode.ENFORCE)
    # 告警分流：去重键不用时间戳；10 分钟未确认即升级；重复风暴合并。
    a1 = security_ops.Alert(name="relay-500", service="relay", severity=security_ops.AlertSeverity.PAGE)
    a2 = security_ops.Alert(name="relay-500", service="relay", severity=security_ops.AlertSeverity.PAGE)
    check("p6-alert-dedup-key", a1.dedup_key() == a2.dedup_key())
    check("p6-alert-route-page", "指挥台推送" in a1.route())
    check("p6-alert-no-escalation-yet", not a1.needs_escalation())
    old = security_ops.Alert(name="relay-500", service="relay",
                             severity=security_ops.AlertSeverity.PAGE,
                             created_at="2026-11-30T00:00:00+00:00")
    check("p6-alert-escalate-10min",
          old.needs_escalation(now=datetime.fromisoformat("2026-11-30T00:11:00+00:00")))
    check("p6-alert-dedupe-storm",
          len(security_ops.dedupe_alerts([a1, a2])) == 1)
    # runbook：C-1 至 C-7 各一页；未知类型不编。
    books = security_ops.build_all_runbooks()
    check("p6-runbooks-7", len(books) == 7 and set(books) == set(security_ops.CRISIS_TYPES))
    md = books["C-1"].render_markdown()
    check("p6-runbook-c1-content",
          "三条首查" in md and "先遏制" in md and "指挥官" in md)
    try:
        security_ops.build_runbook("C-9")
        check("p6-runbook-unknown-blocked", False, "未抛错")
    except ValueError:
        check("p6-runbook-unknown-blocked", True)
    # 密钥轮换：台账先行；明文拒收；观察期未满不得吊销旧密钥；失败可回滚。
    ledger = security_ops.KeyLedger()
    try:
        ledger.register(security_ops.KeyEntry(key_ref="sk-abc123", used_where="x",
                                              accessible_by="y"))
        check("p6-key-ledger-rejects-plaintext", False, "未抛错")
    except ValueError:
        check("p6-key-ledger-rejects-plaintext", True)
    ledger.register(security_ops.KeyEntry(
        key_ref="vault://guardian/keys/relay-upstream",
        used_where="relay 上游调用", accessible_by="大管家 relay 适配器"))
    rot = ledger.start_rotation("vault://guardian/keys/relay-upstream")
    rot.create_new(new_key_ref="vault://guardian/keys/relay-upstream-v2")
    rot.set_new()
    rot.test_new(ok=True)
    try:
        rot.finish()
        check("p6-rotation-finish-blocked-observation", False, "未抛错")
    except ValueError:
        check("p6-rotation-finish-blocked-observation", True)
    rot.finish(now=datetime.fromisoformat("2999-01-01T00:00:00+00:00"))
    check("p6-rotation-done",
          rot.state == security_ops.KeyRotationState.DONE)
    rot2 = ledger.start_rotation("vault://guardian/keys/relay-upstream")
    rot2.create_new(new_key_ref="vault://guardian/keys/relay-upstream-v3")
    rot2.set_new()
    try:
        rot2.test_new(ok=False)
        check("p6-rotation-test-fail-blocks", False, "未抛错")
    except ValueError:
        check("p6-rotation-test-fail-blocks", True)
    rot2.rollback()
    check("p6-rotation-rollback",
          rot2.state == security_ops.KeyRotationState.ROLLED_BACK)
    # 备份恢复：0 个错误即通过；RTO/RPO 按数据逐项定。
    rt_ok = security_ops.record_restore_test(kind="monthly", target="记忆文件",
                                             errors=0, detail="恢复到别处并打开验内容")
    check("p6-restore-pass", rt_ok.passed)
    check("p6-restore-fail",
          not security_ops.record_restore_test(
              kind="monthly", target="记忆文件", errors=1).passed)
    check("p6-backup-rto-rpo",
          security_ops.BACKUP_RTO_RPO["审计日志"]["rpo"].startswith("0"))
    # 行为复盘：抽样比例；技能晋升三门槛 + Noah 批；审计重建复测。
    check("p6-sample-cold-start-full",
          security_ops.sample_traces_for_review(10) == 10)
    check("p6-sample-15pct",
          security_ops.sample_traces_for_review(100) == 15)
    promo = security_ops.check_skill_promotion(
        tools.SkillRecord(name="daily-patrol", description="每日巡检",
                          path="skills/daily-patrol",
                          not_applicable_when="非巡检类任务",
                          verification_rule="20 条真实任务样本回归通过",
                          success_traces=["trace-1", "trace-2"]),
        approved_by="noah")
    check("p6-skill-promotion-noah", promo["passed"] and promo["approved"])
    promo2 = security_ops.check_skill_promotion(
        tools.SkillRecord(name="daily-patrol", description="每日巡检",
                          path="skills/daily-patrol",
                          not_applicable_when="非巡检类任务",
                          verification_rule="20 条真实任务样本回归通过",
                          success_traces=["trace-1", "trace-2"]),
        approved_by="someone")
    check("p6-skill-promotion-non-noah-blocked", not promo2["approved"])
    with tempfile.TemporaryDirectory() as tmp:
        log5 = audit.AuditLog(os.path.join(tmp, "audit.db"))
        log5.append(run_id="run-staged", actor="agent-risk", action="freeze",
                    target="skill-1", result="denied")
        log5.append(run_id="run-staged", actor="supervisor", action="dispatch",
                    target="agent-risk", result="success")
        recon = security_ops.audit_reconstruction_check(log5, run_id="run-staged")
        check("p6-audit-reconstruction", recon["reconstructable"] is True)
        recon2 = security_ops.audit_reconstruction_check(log5, run_id="run-none")
        check("p6-audit-reconstruction-no-run",
              recon2["reconstructable"] is False)
        log5.close()

    print("== 15. 阶段 6（P6）：财务接线（只读核对，不动钱） ==")
    from guardian import finance  # noqa: E402
    from guardian.fallback import FallbackChain  # noqa: E402
    check("p6-idempotency-key",
          finance.idempotency_key("recharge", "ord-1", "wx-123")
          == "recharge:ord-1:wx-123")
    check("p6-idempotency-key-no-channel",
          finance.idempotency_key("point_consume", "task-1") == "point_consume:task-1")
    # 每日对账：无差异明确写“无差异”；差异直升 G2 + 建议冻结（G3），不执行。
    res_ok = finance.reconcile_daily(
        [{"order_id": "o1", "amount_cents": 4000}],
        [{"order_id": "o1", "amount_cents": 4000}],
        [{"order_id": "o1", "amount_cents": 4000}], date="2026-11-29")
    check("p6-reconcile-no-diff",
          res_ok.status == "无差异" and res_ok.diffs == []
          and res_ok.escalate_to is None)
    res_bad = finance.reconcile_daily(
        [{"order_id": "o1", "amount_cents": 4000},
         {"order_id": "o2", "amount_cents": 2000}],
        [{"order_id": "o1", "amount_cents": 4000}],
        [{"order_id": "o1", "amount_cents": 3999},
         {"order_id": "o2", "amount_cents": 2000}], date="2026-11-29")
    check("p6-reconcile-diff-g2-freeze",
          res_bad.status == "有差异" and res_bad.escalate_to == "G2"
          and set(res_bad.freeze_recommendations) == {"o1", "o2"})
    # 收入确认用例数据（设计稿算例：40 元 / 2000 积分，消耗 1000 确认 20 元）。
    EX_CHARGED_CENTS = 4000
    EX_CREDITS = 2000
    EX_CONSUMED = 1000
    EX_RECOGNIZED_CENTS = 2000
    # 分成用例数据（设计稿：模板 90% / Skill 85%；销售 20 元）。
    EX_SALE_CENTS = 2000
    EX_TEMPLATE_SHARE_CENTS = 1800
    EX_SKILL_SHARE_CENTS = 1700
    rec = finance.check_revenue_recognition(
        charged_cents=EX_CHARGED_CENTS, credits_granted=EX_CREDITS, credits_consumed=EX_CONSUMED,
        recognized_cents_reported=EX_RECOGNIZED_CENTS)
    check("p6-revenue-recognition-40-2000",
          rec["expected_recognized_cents"] == EX_RECOGNIZED_CENTS and rec["matches"]
          and rec["prepaid_remaining_cents"] == EX_RECOGNIZED_CENTS)
    rec2 = finance.check_revenue_recognition(
        charged_cents=EX_CHARGED_CENTS, credits_granted=EX_CREDITS, credits_consumed=EX_CONSUMED,
        recognized_cents_reported=EX_CHARGED_CENTS)
    check("p6-revenue-recognition-mismatch", not rec2["matches"])
    # 分成：模板 90% / Skill 85% / Pro 0；提现门槛 100 元。
    split_t = finance.check_settlement_split(
        sale_cents=EX_SALE_CENTS, product_kind="template", creator_share_cents_reported=EX_TEMPLATE_SHARE_CENTS)
    check("p6-split-template-90", split_t["matches"]
          and split_t["expected_creator_share_cents"] == EX_TEMPLATE_SHARE_CENTS)
    split_s = finance.check_settlement_split(
        sale_cents=EX_SALE_CENTS, product_kind="skill", creator_share_cents_reported=EX_SKILL_SHARE_CENTS)
    check("p6-split-skill-85", split_s["matches"])
    split_p = finance.check_settlement_split(
        sale_cents=2000, product_kind="pro_subscription",
        creator_share_cents_reported=0)
    check("p6-split-pro-zero", split_p["matches"])
    check("p6-payout-threshold",
          finance.check_payout_threshold(amount_cents=10000)["meets_threshold"]
          and not finance.check_payout_threshold(amount_cents=9999)["meets_threshold"])
    # 成本熔断：70 黄 / 85 红 / 100 熔断降级 BYOK；无收入数据不判定。
    chain6 = FallbackChain(task_type="general",
                           model_ids=("main-model", "byok:local-model"))
    cb_y = finance.check_circuit_breaker(upstream_cost_cents=7000,
                                         credits_revenue_cents=10000)
    check("p6-circuit-yellow", cb_y["level"] == "yellow")
    cb_r = finance.check_circuit_breaker(upstream_cost_cents=8500,
                                         credits_revenue_cents=10000)
    check("p6-circuit-red", cb_r["level"] == "red")
    cb_b = finance.check_circuit_breaker(upstream_cost_cents=10000,
                                         credits_revenue_cents=10000, chain=chain6)
    check("p6-circuit-breaker-byok",
          cb_b["level"] == "circuit_breaker"
          and cb_b["byok_target"] == "byok:local-model")
    check("p6-circuit-no-data",
          finance.check_circuit_breaker(upstream_cost_cents=0,
                                        credits_revenue_cents=0)["level"] == "no_data")
    # 重定价：未提前 7 天公告即 G3 + 直升 N2；齐全才通过。
    rp = finance.repricing_precheck(announced_days_ago=3,
                                    purchased_credits_locked=True,
                                    announcement_clear=True)
    check("p6-reprice-unannounced-g3",
          not rp["passed"] and "G3" in rp["disposition"])
    rp2 = finance.repricing_precheck(announced_days_ago=7,
                                     purchased_credits_locked=True,
                                     announcement_clear=True)
    check("p6-reprice-ok", rp2["passed"])
    # 证据包：缺一类即不完整；负余额：宽限 −50、上限 500。
    ev = finance.build_dispute_evidence(login_records=[{"user": "u1"}],
                                        credit_usage=[], relay_calls=[{"id": "r1"}])
    check("p6-evidence-incomplete",
          not ev["complete"] and "credit_usage" in ev["missing"][0])
    ev2 = finance.build_dispute_evidence(login_records=[{"user": "u1"}],
                                         credit_usage=[{"credits": 10}],
                                         relay_calls=[{"id": "r1"}])
    check("p6-evidence-complete", ev2["complete"])
    check("p6-negative-grace",
          finance.check_negative_balance(balance_credits=-50)["status"] == "grace")
    check("p6-negative-over-cap",
          finance.check_negative_balance(balance_credits=-501)["status"] == "over_cap")
    check("p6-finance-console-unconnected",
          all(v == "未接通" for k, v in finance.finance_console_status().items()
              if k != "note"))

    print("== 16. 超脑 Phase 1（A1/A2/A3/A7 + 接线） ==")
    # 新增检查在 superbrain/selfcheck_ext.py（sb1–sb18）：探针判定、
    # 健康时间线、诊断规则、维护轮转/清理审批门/证书三档、备份复用、
    # 完整性清单、平台运维接线、路由只挂本路。纯逻辑，不发网络、
    # 不读真实密钥。superbrain 不可导入时记一项失败，不静默跳过。
    try:
        from superbrain import selfcheck_ext  # noqa: E402
    except Exception as exc:  # noqa: BLE001
        check("sb0-superbrain-import", False, repr(exc))
    else:
        for _name, _fn in selfcheck_ext.superbrain_checks():
            try:
                check(_name, bool(_fn()))
            except Exception as exc:  # noqa: BLE001
                check(_name, False, repr(exc))

    print(f"\n通过 {len(PASSES)} 项，失败 {len(FAILURES)} 项")
    if FAILURES:
        print("失败项：" + ", ".join(FAILURES))
        return 1
    print("自检全部通过。")
    return 0


def validate_missing(sheet: "orchestrator.TaskSheet") -> list:
    return orchestrator.validate_task_sheet(sheet)


if __name__ == "__main__":
    raise SystemExit(main())
