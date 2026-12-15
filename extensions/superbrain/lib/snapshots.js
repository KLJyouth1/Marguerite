/* Marguerite 超脑 · 三张只读聚合快照（防御 / 证据链 / 模型预算）
 *
 * 服务端端点（全部 owner_or_extension、全部只读）：
 *   GET /defense/snapshot  → { connected, note?, status, bans, locks, config }
 *   GET /evidence/snapshot → { connected, chain{ok,broken_at}, retention{…}, recent_events[] }
 *   GET /models/snapshot   → { connected, models[], active_model_id, advisor }
 *
 * 归一化口径与 store.js 同一套：字段名**逐字取自服务端**（见 server/app/superbrain/
 * capabilities_api.py 与 defense_api.py / models.py），读不到就是 null / 空数组，
 * 由界面如实显示「暂无数据」或「未接通」——这里绝不补 0、绝不按名字猜字段。
 *
 * 三张卡都不做任何写操作：只读快照是扩展 token 的正规只读通道
 * （defense / evidence 的原始路由只认 owner 会话，扩展 token 进不去）。
 */

const isObj = (v) => Boolean(v) && typeof v === "object" && !Array.isArray(v);
const arr = (v) => (Array.isArray(v) ? v : []);
const num = (v) => (typeof v === "number" && Number.isFinite(v) ? v : null);
const str = (v) => (typeof v === "string" && v.trim() !== "" ? v : "");
const bool = (v) => (typeof v === "boolean" ? v : null);
const idOf = (v) => (v === undefined || v === null ? "" : String(v));

/* ---------- 防御快照 ---------- */

export function normalizeDefense(raw) {
  if (!isObj(raw)) return null;
  const status = isObj(raw.status) ? raw.status : null;
  const config = isObj(raw.config) ? raw.config : null;
  return {
    connected: raw.connected === true,
    note: str(raw.note),
    status: status ? {
      source: str(status.source),
      activeIpBans: num(status.active_ip_bans),
      activeAccountLocks: num(status.active_account_locks),
      manualReviewPending: num(status.manual_review_pending),
      eventsRecorded: num(status.events_recorded),
      at: str(status.at),
      riskTop: arr(status.risk_top).map((row) => ({
        ip: str(row && row.ip),
        reputation: num(row && row.reputation),
        banned: Boolean(row && row.banned === true),
      })).filter((row) => row.ip),
    } : null,
    bans: arr(raw.bans).map((ban) => ({
      ip: str(ban && ban.ip),
      reason: str(ban && ban.reason),
      until: str(ban && ban.until),
      level: num(ban && ban.level),
      needsManualReview: Boolean(ban && ban.needs_manual_review === true),
    })).filter((ban) => ban.ip),
    locks: arr(raw.locks).map((lock) => ({
      account: str(lock && lock.account),
      until: str(lock && lock.until),
      consecutiveLocks: num(lock && lock.consecutive_locks),
    })).filter((lock) => lock.account),
    config: config ? {
      accountFailThreshold: num(config.account_fail_threshold),
      accountFailWindowMinutes: num(config.account_fail_window_minutes),
      accountLockMinutes: num(config.account_lock_minutes),
      ipFailThreshold: num(config.ip_fail_threshold),
      ipFailWindowMinutes: num(config.ip_fail_window_minutes),
      ipBanHours: num(config.ip_ban_hours),
      ipRepeatBanHours: num(config.ip_repeat_ban_hours),
      ipThirdBanDays: num(config.ip_third_ban_days),
      bucketCapacity: num(config.bucket_capacity),
      bucketRefillPerSecond: num(config.bucket_refill_per_second),
      tightenFactor: num(config.tighten_factor),
      allowlistConfigured: bool(config.allowlist_configured),
    } : null,
  };
}

/* ---------- 证据链快照 ---------- */

export function normalizeEvidence(raw) {
  if (!isObj(raw)) return null;
  const chain = isObj(raw.chain) ? raw.chain : null;
  const retention = isObj(raw.retention) ? raw.retention : null;
  return {
    connected: raw.connected === true,
    chain: chain ? { ok: chain.ok === true, brokenAt: str(chain.broken_at) } : null,
    retention: retention ? {
      hotDays: num(retention.hot_days),
      hotDaysDefault: num(retention.hot_days_default),
      coldArchivePrefix: str(retention.cold_archive_prefix),
    } : null,
    events: arr(raw.recent_events).map((event) => ({
      id: idOf(event && event.id),
      createdAt: str(event && event.created_at),
      runId: str(event && event.run_id),
      actor: str(event && event.actor),
      action: str(event && event.action),
      target: str(event && event.target),
      result: str(event && event.result),
    })),
  };
}

/* ---------- 模型快照 ---------- */

export function normalizeModels(raw) {
  if (!isObj(raw)) return null;
  const advisor = isObj(raw.advisor) ? raw.advisor : null;
  return {
    connected: raw.connected === true,
    activeModelId: str(raw.active_model_id),
    models: arr(raw.models).map((model) => ({
      id: str(model && model.id),
      name: str(model && model.name),
      provider: str(model && model.provider),
      protocol: str(model && model.protocol),
      modelName: str(model && model.model_name),
      purposeTags: arr(model && model.purpose_tags).map((tag) => str(tag)).filter(Boolean),
      credentialKind: str(model && model.credential_kind),
      hasSealedCredential: Boolean(model && model.has_sealed_credential === true),
      capabilitiesStale: Boolean(model && model.capabilities_stale === true),
      enabled: Boolean(model && model.enabled === true),
      usedCalls: num(model && model.used_calls),
      usedTokens: num(model && model.used_tokens),
      monthlyCallLimit: num(model && model.monthly_call_limit),
      monthlyTokenLimit: num(model && model.monthly_token_limit),
      budgetPeriod: str(model && model.budget_period),
    })).filter((model) => model.id),
    advisor: advisor ? {
      primaryModelId: str(advisor.primary_model_id),
      advisorModelId: str(advisor.advisor_model_id),
      enabled: advisor.enabled === true,
      taskTypes: arr(advisor.task_types).map((tag) => str(tag)).filter(Boolean),
    } : null,
  };
}

/* ---------- 预算占比（缺任一侧就是 null，不猜） ---------- */

export function budgetRatio(used, limit) {
  const u = num(used);
  const l = num(limit);
  if (u === null || l === null || l <= 0) return null;
  return Math.round((u / l) * 1000) / 10;
}

/* ---------- 分诊：正常折叠、异常展开 ---------- */

/** 防御卡：未接通、或有待复核 / 生效封禁 / 生效锁定都算异常。 */
export function defenseTriage(defense) {
  if (!defense) return { present: false, abnormal: false };
  if (!defense.connected) return { present: true, abnormal: true };
  const status = defense.status;
  const pending = status ? num(status.manualReviewPending) : null;
  return {
    present: true,
    abnormal: Boolean(
      (pending !== null && pending > 0)
      || defense.bans.length > 0
      || defense.locks.length > 0,
    ),
  };
}

/** 证据链卡：未接通、或哈希链校验不过都算异常。 */
export function evidenceTriage(evidence) {
  if (!evidence) return { present: false, abnormal: false };
  if (!evidence.connected) return { present: true, abnormal: true };
  return { present: true, abnormal: Boolean(evidence.chain && evidence.chain.ok === false) };
}

/** 模型卡：未接通、能力清单过期、或任一预算超限都算异常。 */
export function modelsTriage(models) {
  if (!models) return { present: false, abnormal: false };
  if (!models.connected) return { present: true, abnormal: true };
  const over = models.models.some((model) => {
    const calls = budgetRatio(model.usedCalls, model.monthlyCallLimit);
    const tokens = budgetRatio(model.usedTokens, model.monthlyTokenLimit);
    return (calls !== null && calls > 100) || (tokens !== null && tokens > 100);
  });
  return {
    present: true,
    abnormal: Boolean(over || models.models.some((model) => model.capabilitiesStale)),
  };
}
