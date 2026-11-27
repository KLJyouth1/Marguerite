const ADMIN = "/api/gateway/admin";
const store = {
  token: sessionStorage.getItem("mgw.admin") || "",
  org: sessionStorage.getItem("mgw.org") || "",
  tab: "overview",
  kinds: [],
  channels: [],
};

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));
const UI = window.AdminUI || {};

function fmtInt(value) {
  const number = Number(value);
  return Number.isFinite(number) ? number.toLocaleString("zh-CN") : "—";
}

function fmtYuan(minor) {
  const number = Number(minor || 0);
  return `¥${(number / 100).toFixed(2)}`;
}

function stateNode(tab) {
  return $(`#state-${tab}`);
}

function showState(tab, html) {
  const node = stateNode(tab);
  if (node) node.innerHTML = html;
}

function clearState(tab) {
  const node = stateNode(tab);
  if (node) node.innerHTML = "";
}

function errorState(tab, error) {
  const info = UI.errorInfo ? UI.errorInfo(error) : { title: error?.message || "操作失败", hint: "", detail: "" };
  return UI.stateCard
    ? UI.stateCard({ kind: "error", title: info.title, hint: info.hint, detail: info.detail,
        actions: [{ id: "retry", label: "重试" }] })
    : `<div class="au-state au-error"><h3>${info.title}</h3></div>`;
}

function bindStateRetry(tab) {
  const node = stateNode(tab);
  const button = node?.querySelector('[data-au-action="retry"]');
  if (button) button.addEventListener("click", () => refresh());
}

function orgState(tab) {
  return UI.stateCard
    ? UI.stateCard({ kind: "warn", title: "尚未填写组织 ID",
        hint: "配额、用量与日志都按组织查询。在右上角填写组织 ID 后点“连接”。",
        actions: [{ id: "focus-org", label: "去填写组织 ID" }] })
    : `<div class="au-state au-warn"><h3>尚未填写组织 ID</h3></div>`;
}

function bindOrgFocus(tab) {
  const node = stateNode(tab);
  const button = node?.querySelector('[data-au-action="focus-org"]');
  if (button) button.addEventListener("click", () => $("#org-id")?.focus());
}

function tokenState() {
  return UI.stateCard
    ? UI.stateCard({ kind: "warn", title: "尚未连接网关后台",
        hint: "在右上角填写管理员 Token（与官网后台共用 ADMIN_TOKEN）与组织 ID，然后点“连接”。",
        actions: [{ id: "focus-token", label: "去填写 Token" }] })
    : `<div class="au-state au-warn"><h3>尚未连接网关后台</h3></div>`;
}

function bindTokenFocus(tab) {
  const node = stateNode(tab);
  const button = node?.querySelector('[data-au-action="focus-token"]');
  if (button) button.addEventListener("click", () => $("#admin-token")?.focus());
}

function escapeHtml(value) {
  return String(value ?? "").replace(/[&<>"']/g, (ch) => ({
    "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;",
  }[ch]));
}

function fmtTime(ms) {
  if (!ms) return "—";
  const date = new Date(Number(ms));
  return `${date.getMonth() + 1}/${date.getDate()} ${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}:${String(date.getSeconds()).padStart(2, "0")}`;
}

function fmtMicros(micros) {
  const value = Number(micros || 0);
  return `¥${(value / 1_000_000).toFixed(6)}`;
}

function toast(message, bad = false) {
  const node = document.createElement("div");
  node.className = `toast${bad ? " bad" : ""}`;
  node.textContent = message;
  document.body.appendChild(node);
  setTimeout(() => node.remove(), 4200);
}

async function api(path, options = {}) {
  const headers = { "Content-Type": "application/json", ...(options.headers || {}) };
  if (store.token) headers.Authorization = `Bearer ${store.token}`;
  let response;
  try {
    response = await fetch(`${ADMIN}${path}`, { ...options, headers, credentials: "same-origin" });
  } catch (error) {
    const failure = new Error(error?.message || "网络请求失败");
    failure.network = true;
    throw failure;
  }
  const text = await response.text();
  let body = null;
  try { body = text ? JSON.parse(text) : null; } catch { body = { error: text }; }
  if (!response.ok) {
    const message = body?.error || body?.message || body?.code || `HTTP ${response.status}`;
    const failure = new Error(message);
    failure.status = response.status;
    failure.code = body?.code;
    failure.detail = body?.error || "";
    throw failure;
  }
  return body;
}

function tag(value, cls) {
  return `<span class="tag ${cls || ""}">${escapeHtml(value)}</span>`;
}

function setView(tab) {
  store.tab = tab;
  $$("#rail button").forEach((button) => button.classList.toggle("active", button.dataset.tab === tab));
  $$(".view").forEach((view) => view.classList.toggle("active", view.id === `view-${tab}`));
  refresh();
}

async function refresh() {
  const tab = store.tab;
  clearState(tab);
  if (!store.token) {
    showState(tab, tokenState());
    bindTokenFocus(tab);
    if (tab === "overview") $("#overview-kpis").innerHTML = "";
    if (tab === "quota") $("#quota-kpis").innerHTML = "";
    if (tab === "usage") $("#usage-kpis").innerHTML = "";
    return;
  }
  try {
    if (tab === "overview") await loadOverview();
    if (tab === "channels") await loadChannels();
    if (tab === "quota") await loadQuota();
    if (tab === "usage") await loadUsage();
    if (tab === "logs") await loadLogs();
  } catch (error) {
    showState(tab, errorState(tab, error));
    bindStateRetry(tab);
  }
}

/* ---------------------------------------------------------------- 总览 */
function hourLabel(date) {
  return `${String(date.getHours()).padStart(2, "0")}:00`;
}

async function loadOverview() {
  const global = await api("/overview");
  let usage = { data: [], reconcile: {} };
  let logs = { requests: [] };
  if (store.org) {
    const query = `org_id=${encodeURIComponent(store.org)}&limit=100`;
    const [usageResult, logsResult] = await Promise.allSettled([
      api(`/usage?${query}`),
      api(`/logs?${query}`),
    ]);
    if (usageResult.status === "fulfilled") usage = usageResult.value;
    if (logsResult.status === "fulfilled") logs = logsResult.value;
  }

  const rows = usage.data || [];
  const requests = logs.requests || [];
  const reconcile = usage.reconcile || {};
  const successRate = Number(global.success_rate_24h || 0);
  $("#overview-headline").textContent = `网关在线 · 成功率 ${(successRate * 100).toFixed(1)}%`;
  const stamp = new Date();
  $("#overview-subline").textContent = store.org
    ? `最近 24h · 账实差额 ${fmtYuan(reconcile.delta_minor || 0)} · ${store.org} · 更新 ${String(stamp.getHours()).padStart(2, "0")}:${String(stamp.getMinutes()).padStart(2, "0")}:${String(stamp.getSeconds()).padStart(2, "0")}`
    : "填写组织 ID 后可查看模型用量分布与最近请求；上方为全局 24h 统计";

  $("#overview-kpis").innerHTML = [
    ["24h 请求", fmtInt(global.requests_24h), "成功与失败都计入"],
    ["24h Tokens", fmtInt(global.tokens_24h), "输入 + 输出"],
    ["24h 消费", fmtYuan(Math.round(Number(global.amount_micros_24h || 0) / 10000)), `整数微单位 ${fmtInt(global.amount_micros_24h)}`],
    ["成功率", `${(successRate * 100).toFixed(1)}%`, global.requests_24h ? "按请求数" : "尚无请求"],
    ["活跃密钥", fmtInt(global.active_keys), "未吊销"],
    ["启用渠道", fmtInt(global.channels), "可服务上游"],
  ].map(([label, value, note]) => `<div class="kpi"><span>${label}</span><b class="au-num">${value}</b><em>${note}</em></div>`).join("");

  // 24h 请求密度：按整点分桶，最后一格是当前小时。
  const end = new Date(stamp.getFullYear(), stamp.getMonth(), stamp.getDate(), stamp.getHours());
  const buckets = new Array(24).fill(0);
  requests.forEach((row) => {
    const started = Number(row.started_at_ms || 0);
    if (!started) return;
    // 必须先归到整点再求差：本小时内的请求晚于 `end`（整点），直接相减是负数，
    // 会被 diff>=0 滤掉 —— 结果就是「有请求但 24 根柱子全是 0」（实测首轮即如此）。
    const hour = new Date(started);
    hour.setMinutes(0, 0, 0);
    const diff = Math.round((end.getTime() - hour.getTime()) / 3_600_000);
    if (diff >= 0 && diff < 24) buckets[23 - diff] += 1;
  });
  const peak = Math.max(1, ...buckets);
  $("#overview-bars").innerHTML = buckets.map((count, index) => {
    const hour = new Date(end.getTime() - (23 - index) * 3_600_000);
    const label = index % 4 === 0 ? hourLabel(hour) : "";
    const height = count ? Math.max(4, Math.round((count / peak) * 100)) : 2;
    return `<div class="bar ${count ? "" : "zero"}" style="height:${height}%" title="${hourLabel(hour)} · ${count} 次"><span>${label}</span></div>`;
  }).join("");
  $("#overview-bars-hint").textContent = store.org
    ? `最近 24h 共 ${fmtInt(requests.length)} 条请求记录；峰值 ${fmtInt(peak)} 次/小时。`
    : "填写组织 ID 后按小时展示真实请求密度。";

  // 模型分布：只聚合公开身份。
  const byModel = new Map();
  rows.forEach((row) => {
    const key = row.public_model || "—";
    const current = byModel.get(key) || { tokens: 0, micros: 0, calls: 0 };
    current.tokens += Number(row.total_tokens || 0);
    current.micros += Number(row.amount_micros || 0);
    current.calls += 1;
    byModel.set(key, current);
  });
  const models = Array.from(byModel.entries())
    .sort((left, right) => right[1].tokens - left[1].tokens)
    .slice(0, 6);
  const topTokens = models.length ? Math.max(1, models[0][1].tokens) : 1;
  $("#overview-models").innerHTML = models.length
    ? models.map(([name, info]) => `<div class="nexus-rank">
        <div class="row"><b>${escapeHtml(name)}</b><span>${fmtInt(info.tokens)} tok · ${fmtMicros(info.micros)}</span></div>
        <div class="track"><div class="fill" style="width:${Math.max(3, Math.round((info.tokens / topTokens) * 100))}%"></div></div>
      </div>`).join("")
    : `<div class="nexus-empty">${store.org ? "当前组织还没有用量记录。" : "填写组织 ID 后显示模型分布。"}</div>`;

  $("#overview-recent tbody").innerHTML = requests.slice(0, 8).map((row) => `<tr>
    <td class="mono">${fmtTime(row.started_at_ms)}</td>
    <td class="mono">${escapeHtml(row.request_id)}</td>
    <td>${escapeHtml(row.public_model)}</td>
    <td>${row.status === "succeeded" ? tag("成功", "ok") : row.status === "client_aborted" ? tag("中断", "warn") : tag(row.status, "bad")}</td>
    <td class="mono au-num">${fmtInt(row.total_tokens ?? 0)}</td>
    <td class="mono au-num">${row.finished_at_ms ? `${fmtInt(row.finished_at_ms - row.started_at_ms)} ms` : "—"}</td>
  </tr>`).join("") || `<tr><td colspan="6" class="hint">${store.org ? "暂无请求。网关收到第一次调用后出现。" : "填写组织 ID 后显示最近请求。"}</td></tr>`;
}

/* ---------------------------------------------------------------- 渠道 */
async function loadChannels() {
  const data = await api("/channels");
  store.channels = data.data || [];
  const enabled = store.channels.filter((item) => item.enabled);
  const unhealthy = enabled.filter((item) => item.health && item.health.ok === false);
  const licensed = enabled.filter((item) => item.source_type === "licensed");
  $("#channel-kpis").innerHTML = [
    ["启用渠道", enabled.length, `${store.channels.length} 个总数`],
    ["授权渠道", licensed.length, "licensed"],
    ["健康异常", unhealthy.length, "最近 5 分钟探测失败"],
    ["可服务模型", new Set(enabled.flatMap((item) => (item.models || []).map((model) => model.public_id))).size, "去重后"],
  ].map(([label, value, note]) => `<div class="kpi"><span>${label}</span><b class="au-num">${fmtInt(value)}</b><em>${note}</em></div>`).join("");

  const tbody = $("#channel-table tbody");
  if (!store.channels.length) {
    tbody.innerHTML = `<tr><td colspan="8" class="hint">还没有渠道。新建一个自托管或 BYOK 渠道即可开始。</td></tr>`;
    return;
  }
  tbody.innerHTML = store.channels.map((item) => {
    const health = item.health?.ok;
    const healthTag = health === true ? tag("正常", "ok") : health === false ? tag("异常", "bad") : tag("未探测", "warn");
    const source = item.source_type === "self_hosted" ? tag("自托管", "info")
      : item.source_type === "byok" ? tag("BYOK", "warn") : tag("企业授权", "ok");
    const credential = item.credential_kind === "none" ? "none"
      : `${item.credential_kind}:${item.credential_ref || (item.has_secret ? "••••" : "—")}`;
    return `<tr>
      <td><strong>${escapeHtml(item.name)}</strong><div class="hint mono">${escapeHtml(item.id)}</div></td>
      <td>${source}</td>
      <td>${escapeHtml(item.provider)}</td>
      <td class="mono">${(item.models || []).map((model) => `${escapeHtml(model.public_id)} → ${escapeHtml(model.upstream_model)}@${escapeHtml(model.version)}`).join("<br>")}</td>
      <td class="mono">${escapeHtml(credential)}</td>
      <td>${healthTag}</td>
      <td>${item.enabled ? tag("启用", "ok") : tag("停用", "")}</td>
      <td>
        <button class="btn small" data-probe="${item.id}">探测</button>
        <button class="btn small" data-edit="${item.id}">编辑</button>
        ${item.enabled ? `<button class="btn small danger" data-disable="${item.id}">停用</button>` : ""}
      </td>
    </tr>`;
  }).join("");

  $$("[data-probe]").forEach((button) => button.addEventListener("click", async () => {
    button.disabled = true;
    try { const result = await api(`/channels/${button.dataset.probe}/probe`, { method: "POST" }); toast(`探测完成：${result.health?.ok === true ? "正常" : result.health?.detail || "失败"}`); await loadChannels(); }
    catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
    finally { button.disabled = false; }
  }));
  $$("[data-disable]").forEach((button) => button.addEventListener("click", async () => {
    const channel = store.channels.find((item) => item.id === button.dataset.disable);
    if (!confirm(`停用渠道「${channel?.name || button.dataset.disable}」？停用后网关立即停止向它转发。`)) return;
    try { await api(`/channels/${button.dataset.disable}`, { method: "DELETE" }); toast("渠道已停用"); await loadChannels(); }
    catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  }));
  $$("[data-edit]").forEach((button) => button.addEventListener("click", () => {
    const channel = store.channels.find((item) => item.id === button.dataset.edit);
    if (channel) openChannelForm(channel);
  }));
}

function defaultModels() {
  return JSON.stringify([{
    public_id: "marguerite-chat-pro",
    upstream_model: "upstream-model-v1",
    version: "2026-11",
    capabilities: { stream: true, tools: true, vision: false, context_window: 32768, max_output: 4096 },
    price: { currency: "CNY", input_micros_per_mtok: 1000000, output_micros_per_mtok: 2000000, cached_input_micros_per_mtok: 200000 },
  }], null, 2);
}

async function loadKinds() {
  if (store.kinds.length) return;
  const data = await api("/channel-kinds");
  store.kinds = data.data || [];
  $("#kind-select").innerHTML = store.kinds.map((item) => `<option value="${escapeHtml(item.kind)}">${escapeHtml(item.kind)} · ${escapeHtml(item.source_type)}</option>`).join("");
}

function openChannelForm(channel = null) {
  const form = $("#channel-form");
  form.reset();
  form.dataset.id = channel?.id || "";
  $("#channel-form-title").textContent = channel ? "编辑渠道" : "新建渠道";
  $("#channel-hint").textContent = "";
  form.elements.models.value = defaultModels();
  if (channel) {
    form.elements.name.value = channel.name;
    form.elements.kind.value = channel.kind;
    form.elements.provider.value = channel.provider;
    form.elements.base_url.value = channel.base_url;
    form.elements.credential_kind.value = channel.credential_kind;
    form.elements.credential_ref.value = channel.credential_ref || "";
    form.elements.authorization_ref.value = channel.authorization_ref || "";
    form.elements.priority.value = channel.priority;
    form.elements.weight.value = channel.weight;
    form.elements.models.value = JSON.stringify(channel.models, null, 2);
  }
  $("#channel-dialog").showModal();
}

async function submitChannel(event) {
  event.preventDefault();
  const form = $("#channel-form");
  const hint = $("#channel-hint");
  hint.textContent = "";
  let models;
  try {
    models = JSON.parse(form.elements.models.value);
    if (!Array.isArray(models) || !models.length) throw new Error("empty");
  } catch (_error) {
    hint.textContent = "模型声明必须是合法 JSON 数组，且至少一项。检查引号、逗号、括号；需要模板可清空后重填。";
    form.elements.models.focus();
    return;
  }
  const priority = Number(form.elements.priority.value || 100);
  const weight = Number(form.elements.weight.value || 1);
  if (!Number.isFinite(priority) || priority < 0 || !Number.isFinite(weight) || weight < 0) {
    hint.textContent = "优先级与权重必须是不小于 0 的数字。";
    return;
  }
  const payload = {
    name: form.elements.name.value.trim(),
    kind: form.elements.kind.value,
    provider: form.elements.provider.value.trim(),
    base_url: form.elements.base_url.value.trim(),
    credential_kind: form.elements.credential_kind.value,
    credential_ref: form.elements.credential_ref.value.trim(),
    authorization_ref: form.elements.authorization_ref.value.trim(),
    priority,
    weight,
    models,
  };
  const secret = form.elements.credential_secret.value;
  if (secret) payload.credential_secret = secret;
  try {
    if (form.dataset.id) await api(`/channels/${form.dataset.id}`, { method: "PUT", body: JSON.stringify(payload) });
    else await api("/channels", { method: "POST", body: JSON.stringify(payload) });
    $("#channel-dialog").close();
    toast("渠道已保存");
    await loadChannels();
  } catch (error) {
    const info = UI.errorInfo ? UI.errorInfo(error) : { title: error.message, detail: "" };
    hint.textContent = info.title + (info.detail && info.detail !== info.title ? `：${info.detail}` : "");
  }
}

/* ---------------------------------------------------------------- 配额 */
async function loadQuota() {
  if (!store.org) {
    $("#quota-kpis").innerHTML = "";
    showState("quota", orgState("quota"));
    bindOrgFocus("quota");
    return;
  }
  let data;
  try {
    data = await api(`/quota?org_id=${encodeURIComponent(store.org)}`);
  } catch (error) {
    if (error.status === 404) {
      $("#quota-kpis").innerHTML = "";
      showState("quota", UI.stateCard
        ? UI.stateCard({ kind: "error", title: `组织 ${store.org} 不存在或尚未开通计费账户`,
            hint: "核对组织 ID（通常以 org_ 开头）。新组织需要先下单、发放套餐或充值，才会有配额与钱包记录。",
            actions: [{ id: "retry", label: "重试" }, { id: "focus-org", label: "修改组织 ID" }] })
        : "组织不存在");
      bindStateRetry("quota");
      bindOrgFocus("quota");
      return;
    }
    throw error;
  }
  const token = data.token;
  const wallet = data.wallet;
  const reconcile = data.reconcile;
  $("#quota-kpis").innerHTML = [
    ["可用 Token", token ? fmtInt(token.available) : "无套餐", token ? `周期至 ${fmtTime(token.period_end_ms)}` : "仅钱包计费"],
    ["可用余额", fmtYuan(wallet.available_minor), `账面 ${fmtYuan(wallet.balance_minor)}`],
    ["冻结中", `${fmtInt(token?.held || 0)} tok`, `${fmtYuan(wallet.held_minor)}`],
    ["对账差额", fmtYuan(reconcile.delta_minor), reconcile.delta_minor === 0 ? "账实一致" : "需排查（见下方流水）"],
  ].map(([label, value, note]) => `<div class="kpi"><span>${label}</span><b class="au-num">${value}</b><em>${note}</em></div>`).join("");

  $("#quota-ledger tbody").innerHTML = (data.quota_ledger || []).map((entry) => `<tr>
    <td class="mono">${fmtTime(entry.created_at_ms)}</td><td>${escapeHtml(entry.reason)}</td>
    <td class="mono au-num">${entry.delta > 0 ? "+" : ""}${fmtInt(entry.delta)}</td><td class="mono au-num">${fmtInt(entry.balance_after)}</td>
  </tr>`).join("") || `<tr><td colspan="4" class="hint">暂无额度流水。发放套餐或后台调整额度后出现。</td></tr>`;

  $("#wallet-ledger tbody").innerHTML = (data.wallet_ledger || []).map((entry) => `<tr>
    <td class="mono">${fmtTime(entry.created_at_ms)}</td><td>${escapeHtml(entry.reason)}</td>
    <td>${escapeHtml(entry.direction)}</td><td class="mono au-num">${fmtYuan(entry.amount_minor)}</td><td class="mono au-num">${fmtYuan(entry.balance_after_minor)}</td>
  </tr>`).join("") || `<tr><td colspan="5" class="hint">暂无钱包流水。充值或消费后出现。</td></tr>`;
}

async function submitTopup(event) {
  event.preventDefault();
  const form = $("#topup-form");
  if (!store.org) { $("#topup-hint").textContent = "先填写组织 ID"; return; }
  const amount = Number(form.elements.amount_minor.value);
  if (!Number.isFinite(amount) || amount <= 0) {
    $("#topup-hint").textContent = "充值金额必须大于 0 分。";
    form.elements.amount_minor.focus();
    return;
  }
  if (!confirm(`向组织 ${store.org} 充值 ¥${(amount / 100).toFixed(2)}？会写入钱包与借贷分录。`)) return;
  const payload = {
    org_id: store.org,
    amount_minor: amount,
    idempotency_key: form.elements.idempotency_key.value.trim() || undefined,
  };
  try {
    await api("/quota/topup", { method: "POST", body: JSON.stringify(payload) });
    $("#topup-hint").textContent = "充值成功，已回读余额。";
    form.elements.idempotency_key.value = "";
    await loadQuota();
  } catch (error) {
    const info = UI.errorInfo ? UI.errorInfo(error) : { title: error.message };
    $("#topup-hint").textContent = info.title;
  }
}

/* ---------------------------------------------------------------- 用量 */
async function loadUsage() {
  if (!store.org) {
    $("#usage-kpis").innerHTML = "";
    showState("usage", orgState("usage"));
    bindOrgFocus("usage");
    return;
  }
  let data;
  try {
    data = await api(`/usage?org_id=${encodeURIComponent(store.org)}&limit=100`);
  } catch (error) {
    if (error.status === 404) {
      $("#usage-kpis").innerHTML = "";
      showState("usage", UI.stateCard
        ? UI.stateCard({ kind: "error", title: `组织 ${store.org} 不存在`,
            hint: "核对组织 ID 后重试；新组织产生第一次调用后才有用量。",
            actions: [{ id: "retry", label: "重试" }, { id: "focus-org", label: "修改组织 ID" }] })
        : "组织不存在");
      bindStateRetry("usage");
      bindOrgFocus("usage");
      return;
    }
    throw error;
  }
  const rows = data.data || [];
  const reconcile = data.reconcile || {};
  const tokens = rows.reduce((sum, row) => sum + Number(row.total_tokens || 0), 0);
  const micros = rows.reduce((sum, row) => sum + Number(row.amount_micros || 0), 0);
  $("#usage-kpis").innerHTML = [
    ["用量事件", fmtInt(rows.length), "最近 100 条"],
    ["Tokens", fmtInt(tokens), "含输入与输出"],
    ["金额", fmtMicros(micros), `整数微单位（1 元 = ${fmtInt(1000000)}）`],
    ["账实差额", fmtYuan(reconcile.delta_minor || 0), reconcile.delta_minor === 0 ? "已对上" : "需排查"],
  ].map(([label, value, note]) => `<div class="kpi"><span>${label}</span><b class="au-num">${value}</b><em>${note}</em></div>`).join("");

  $("#usage-table tbody").innerHTML = rows.map((row) => `<tr>
    <td class="mono">${fmtTime(row.created_at_ms)}</td>
    <td class="mono">${escapeHtml(row.request_id)}</td>
    <td>${escapeHtml(row.public_model)}</td>
    <td class="mono">${escapeHtml(row.upstream_provider)} / ${escapeHtml(row.upstream_model)}@${escapeHtml(row.upstream_version)}</td>
    <td>${tag(row.source_type, "info")}</td>
    <td class="mono au-num">${fmtInt(row.prompt_tokens)}+${fmtInt(row.completion_tokens)}=${fmtInt(row.total_tokens)}<div class="hint">${escapeHtml(row.usage_source)}</div></td>
    <td class="mono au-num">${fmtInt(row.amount_micros)}<div class="hint">${fmtMicros(row.amount_micros)}</div></td>
  </tr>`).join("") || `<tr><td colspan="7" class="hint">暂无用量。网关完成第一次转发后，这里按请求逐条出现。</td></tr>`;
}

/* ---------------------------------------------------------------- 日志 */
async function loadLogs() {
  if (!store.org) {
    showState("logs", orgState("logs"));
    bindOrgFocus("logs");
    return;
  }
  let data;
  try {
    data = await api(`/logs?org_id=${encodeURIComponent(store.org)}&limit=100`);
  } catch (error) {
    if (error.status === 404) {
      showState("logs", UI.stateCard
        ? UI.stateCard({ kind: "error", title: `组织 ${store.org} 不存在`,
            hint: "核对组织 ID 后重试。请求日志按组织隔离，不会跨组织展示。",
            actions: [{ id: "retry", label: "重试" }, { id: "focus-org", label: "修改组织 ID" }] })
        : "组织不存在");
      bindStateRetry("logs");
      bindOrgFocus("logs");
      return;
    }
    throw error;
  }
  $("#request-table tbody").innerHTML = (data.requests || []).map((row) => `<tr>
    <td class="mono">${fmtTime(row.started_at_ms)}</td>
    <td class="mono">${escapeHtml(row.request_id)}</td>
    <td>${escapeHtml(row.public_model)}</td>
    <td class="mono">${escapeHtml(row.upstream_model)}@${escapeHtml(row.upstream_version)}</td>
    <td>${row.status === "succeeded" ? tag("成功", "ok") : row.status === "client_aborted" ? tag("中断", "warn") : tag(row.status, "bad")}</td>
    <td class="mono">${row.http_status ?? "—"}</td>
    <td class="mono au-num">${fmtInt(row.total_tokens ?? 0)}</td>
    <td class="mono au-num">${row.finished_at_ms ? `${fmtInt(row.finished_at_ms - row.started_at_ms)} ms` : "—"}</td>
  </tr>`).join("") || `<tr><td colspan="8" class="hint">暂无请求。网关收到调用后按请求逐条记录。</td></tr>`;

  $("#audit-table tbody").innerHTML = (data.audit || []).map((row) => `<tr>
    <td class="mono">${fmtTime(row.created_at_ms)}</td>
    <td>${escapeHtml(row.actor)}</td>
    <td class="mono">${escapeHtml(row.action)}</td>
    <td class="mono">${escapeHtml(row.target)}</td>
    <td class="mono"><span class="au-clip wide" title="${escapeHtml(row.detail_json || "")}">${escapeHtml(row.detail_json || "—")}</span></td>
  </tr>`).join("") || `<tr><td colspan="5" class="hint">暂无审计。后台改配额、改密钥后追加。</td></tr>`;
}

/* ---------------------------------------------------------------- 密钥 */
function openKeyForm() {
  if (!store.org) { toast("先填写组织 ID", true); return; }
  $("#key-form").reset();
  $("#key-result").textContent = "";
  $("#key-hint").textContent = "";
  $("#key-dialog").showModal();
}

async function submitKey(event) {
  event.preventDefault();
  const form = $("#key-form");
  const rpm = Number(form.elements.rpm.value || 0);
  if (!Number.isFinite(rpm) || rpm < 0) {
    $("#key-hint").textContent = "RPM 必须是不小于 0 的整数。";
    form.elements.rpm.focus();
    return;
  }
  const payload = {
    org_id: store.org,
    name: form.elements.name.value.trim() || "default",
    rpm,
    allowed_models: form.elements.allowed_models.value.split(",").map((item) => item.trim()).filter(Boolean),
  };
  try {
    const data = await api("/keys", { method: "POST", body: JSON.stringify(payload) });
    $("#key-result").textContent = `只显示一次，请立即保存：\n${data.key}`;
    $("#key-hint").textContent = "签发成功";
  } catch (error) {
    const info = UI.errorInfo ? UI.errorInfo(error) : { title: error.message };
    $("#key-hint").textContent = info.title;
  }
}

/* ---------------------------------------------------------------- 启动 */
function bind() {
  $$("#rail button").forEach((button) => button.addEventListener("click", () => setView(button.dataset.tab)));
  $("#connect").addEventListener("click", async () => {
    store.token = $("#admin-token").value.trim();
    store.org = $("#org-id").value.trim();
    sessionStorage.setItem("mgw.admin", store.token);
    sessionStorage.setItem("mgw.org", store.org);
    if (!store.token) {
      toast("请先填写管理员 Token", true);
      $("#admin-token").focus();
      return;
    }
    try {
      await api("/overview");
      toast("已连接");
      await refresh();
    } catch (error) {
      const info = UI.errorInfo ? UI.errorInfo(error) : { title: error.message };
      toast(info.title, true);
      showState(store.tab, errorState(store.tab, error));
      bindStateRetry(store.tab);
    }
  });
  $("#open-channel-form").addEventListener("click", async () => {
    try { await loadKinds(); openChannelForm(); } catch (error) { toast(error.message, true); }
  });
  $("#close-channel-form").addEventListener("click", () => $("#channel-dialog").close());
  $("#channel-form").addEventListener("submit", submitChannel);
  $("#open-key-form").addEventListener("click", openKeyForm);
  $("#close-key-form").addEventListener("click", () => $("#key-dialog").close());
  $("#key-form").addEventListener("submit", submitKey);
  $("#refresh-quota").addEventListener("click", () => loadQuota().catch((error) => toast(error.message, true)));
  $("#refresh-usage").addEventListener("click", () => loadUsage().catch((error) => toast(error.message, true)));
  $("#refresh-logs").addEventListener("click", () => loadLogs().catch((error) => toast(error.message, true)));
  $("#refresh-overview").addEventListener("click", () => loadOverview().catch((error) => toast(error.message, true)));
  $("#topup-form").addEventListener("submit", submitTopup);
}

$("#admin-token").value = store.token;
$("#org-id").value = store.org;
bind();
if (store.token) refresh();
