/* Marguerite 超脑 · 三张只读能力卡的渲染（操控台与值班大屏共用）
 *
 * 只负责把 lib/snapshots.js 归一化后的数据画成 HTML 片段：
 *   - 端点缺失 / 形状不对（normalize* 返回 null）→ 「暂无数据」；
 *   - 服务端明说未接通（connected === false）→ 如实显示「未接通」或服务端给的说明；
 *   - 字段缺失一律显示「—」，不补 0、不猜。
 * 颜色与结构走 lib/ui.css 的令牌，这里不写死任何色值。
 */

import { t } from "./contract.js";
import { escapeHtml } from "./api.js";
import { fmtTime } from "./store.js";
import { budgetRatio } from "./snapshots.js";

export const emptyBox = () => `<div class="empty" data-empty="1">${escapeHtml(t("common.noData"))}</div>`;
export const loadingBox = () => `<div class="empty" data-loading="1">${escapeHtml(t("common.loading"))}</div>`;

const fmtNum = (v) => (v === null || v === undefined ? t("common.dash") : String(v));

const kv = (label, value, key) =>
  `<div class="kv"><span>${escapeHtml(label)}</span><b data-k="${escapeHtml(key)}">${escapeHtml(fmtNum(value))}</b></div>`;

/* ---------- 防御快照 ---------- */

export function defenseCardHtml(defense) {
  if (!defense) return emptyBox();
  if (!defense.connected) {
    return `<div class="block__note" data-connected="0">${escapeHtml(defense.note || t("snap.notConnected"))}</div>`;
  }
  const parts = [];
  const s = defense.status;
  if (s) {
    parts.push(`<div class="kvs">
      ${kv(t("snap.defense.bans"), s.activeIpBans, "bans")}
      ${kv(t("snap.defense.locks"), s.activeAccountLocks, "locks")}
      ${kv(t("snap.defense.review"), s.manualReviewPending, "review")}
    </div>`);
  }
  parts.push(defense.bans.length
    ? `<ul class="rows" data-rows="bans">${defense.bans.map((ban) => `<li data-ip="${escapeHtml(ban.ip)}">${escapeHtml(t("snap.defense.banRow", {
      ip: ban.ip, reason: ban.reason || t("common.dash"), until: fmtTime(ban.until),
    }))}${ban.needsManualReview ? ` · ${escapeHtml(t("snap.defense.review"))}` : ""}</li>`).join("")}</ul>`
    : `<div class="block__note" data-empty-bans="1">${escapeHtml(t("common.noData"))}</div>`);
  if (defense.locks.length) {
    parts.push(`<ul class="rows" data-rows="locks">${defense.locks.map((lock) => `<li data-account="${escapeHtml(lock.account)}">${escapeHtml(t("snap.defense.lockRow", {
      account: lock.account, n: fmtNum(lock.consecutiveLocks), until: fmtTime(lock.until),
    }))}</li>`).join("")}</ul>`);
  }
  if (s && s.riskTop.length) {
    parts.push(`<div class="block__note">${escapeHtml(t("snap.defense.risk"))}</div>
      <ul class="rows" data-rows="risk">${s.riskTop.map((row) => `<li data-ip="${escapeHtml(row.ip)}">${escapeHtml(t("snap.defense.riskRow", {
      ip: row.ip, score: fmtNum(row.reputation), banned: row.banned ? t("common.yes") : t("common.no"),
    }))}</li>`).join("")}</ul>`);
  }
  const c = defense.config;
  if (c && c.ipFailThreshold !== null && c.ipFailWindowMinutes !== null && c.ipBanHours !== null) {
    parts.push(`<div class="block__note" data-config="1">${escapeHtml(t("snap.defense.threshold", {
      ip: fmtNum(c.ipFailThreshold), window: fmtNum(c.ipFailWindowMinutes), hours: fmtNum(c.ipBanHours),
    }))}</div>`);
  }
  return parts.join("");
}

/* ---------- 审计证据链 ---------- */

export function evidenceCardHtml(evidence) {
  if (!evidence) return emptyBox();
  if (!evidence.connected) {
    return `<div class="block__note" data-connected="0">${escapeHtml(t("snap.notConnected"))}</div>`;
  }
  const parts = [];
  if (evidence.chain) {
    parts.push(`<div class="block__note" data-chain="${evidence.chain.ok ? "ok" : "broken"}">${escapeHtml(
      evidence.chain.ok
        ? t("snap.evidence.chainOk")
        : t("snap.evidence.chainBroken", { at: evidence.chain.brokenAt || t("common.dash") }),
    )}</div>`);
  }
  if (evidence.retention && evidence.retention.hotDays !== null) {
    parts.push(`<div class="block__note" data-retention="1">${escapeHtml(t("snap.evidence.retention", {
      days: fmtNum(evidence.retention.hotDays), def: fmtNum(evidence.retention.hotDaysDefault),
    }))}</div>`);
  }
  parts.push(evidence.events.length
    ? `<div class="block__note">${escapeHtml(t("snap.evidence.events"))}</div>
      <ul class="rows" data-rows="events">${evidence.events.map((event) => `<li data-event="${escapeHtml(event.id)}">${escapeHtml(t("snap.evidence.eventRow", {
      action: event.action || t("common.dash"),
      target: event.target || t("common.dash"),
      result: event.result || t("common.dash"),
      time: fmtTime(event.createdAt),
    }))}</li>`).join("")}</ul>`
    : `<div class="block__note" data-empty-events="1">${escapeHtml(t("common.noData"))}</div>`);
  return parts.join("");
}

/* ---------- 模型与预算 ---------- */

export function modelsCardHtml(models) {
  if (!models) return emptyBox();
  if (!models.connected) {
    return `<div class="block__note" data-connected="0">${escapeHtml(t("snap.notConnected"))}</div>`;
  }
  const parts = [];
  parts.push(`<div class="block__note" data-active="${escapeHtml(models.activeModelId || "")}">${escapeHtml(
    models.activeModelId ? t("snap.models.active", { id: models.activeModelId }) : t("snap.models.none"),
  )}</div>`);
  parts.push(models.models.length
    ? `<ul class="rows" data-rows="models">${models.models.map((model) => {
      const calls = budgetRatio(model.usedCalls, model.monthlyCallLimit);
      const tokens = budgetRatio(model.usedTokens, model.monthlyTokenLimit);
      const usage = t("snap.models.usage", {
        calls: fmtNum(model.usedCalls), callLimit: fmtNum(model.monthlyCallLimit),
        tokens: fmtNum(model.usedTokens), tokenLimit: fmtNum(model.monthlyTokenLimit),
      });
      const marks = [];
      if (calls !== null) marks.push(`${calls}%`);
      if (tokens !== null) marks.push(`${tokens}%`);
      const flags = [];
      if (model.capabilitiesStale) flags.push(t("snap.models.stale"));
      if (model.hasSealedCredential) flags.push(t("snap.models.sealed"));
      const title = `${model.name || model.id} · ${model.provider || t("common.dash")} · ${model.modelName || t("common.dash")}`;
      const detail = `${usage}${marks.length ? ` · ${marks.join(" / ")}` : ""}${flags.length ? ` · ${flags.join(" · ")}` : ""}`;
      return `<li data-model="${escapeHtml(model.id)}">${escapeHtml(title)}<span>${escapeHtml(detail)}</span></li>`;
    }).join("")}</ul>`
    : `<div class="block__note" data-empty-models="1">${escapeHtml(t("common.noData"))}</div>`);
  if (models.advisor) {
    parts.push(`<div class="block__note" data-advisor="${models.advisor.enabled ? "on" : "off"}">${escapeHtml(
      models.advisor.enabled
        ? t("snap.models.advisor", {
          primary: models.advisor.primaryModelId || t("common.dash"),
          advisor: models.advisor.advisorModelId || t("common.dash"),
        })
        : t("snap.models.advisorOff"),
    )}</div>`);
  }
  return parts.join("");
}
