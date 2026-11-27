const ADMIN = "/api/commerce/admin";
const UI = window.AdminUI || {};
/* 价格/额度表默认值：字段缺失时按这套口径回填，属于契约而非可调参数。 */
const TOAST_DISMISS_MS = 4200;
const ZERO = 0;
const DEFAULT_SORT_ORDER = 100;
const DEFAULT_SEATS = 1;

const state = {
  token: sessionStorage.getItem("mgc.admin") || "",
  view: "overview",
  overview: null,
  models: [],
  plans: [],
  rights: [],
  packs: [],
  orders: [],
  pending: null,
};

const $ = (selector, root = document) => root.querySelector(selector);
const $$ = (selector, root = document) => Array.from(root.querySelectorAll(selector));
const esc = (value) => (UI.esc ? UI.esc(value) : String(value ?? ""));
const fmtInt = (value) => Number(value || 0).toLocaleString("zh-CN");
const money = (minor) => `¥${(Number(minor || 0) / 100).toLocaleString("zh-CN", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
const micros = (value) => `¥${(Number(value || 0) / 1_000_000).toFixed(2)}`;

function tokenText(value) {
  const number = Number(value || 0);
  if (number >= 1_000_000_000) return `${(number / 1_000_000_000).toFixed(number % 1_000_000_000 ? 1 : 0)}B`;
  if (number >= 1_000_000) return `${(number / 1_000_000).toFixed(number % 1_000_000 ? 1 : 0)}M`;
  if (number >= 1_000) return `${(number / 1_000).toFixed(0)}K`;
  return fmtInt(number);
}

function toast(message, bad = false) {
  const node = document.createElement("div");
  node.className = `toast${bad ? " bad" : ""}`;
  node.textContent = message;
  document.body.appendChild(node);
  setTimeout(() => node.remove(), TOAST_DISMISS_MS);
}

async function api(path, options = {}) {
  const headers = { "Content-Type": "application/json", ...(options.headers || {}) };
  if (state.token) headers.Authorization = `Bearer ${state.token}`;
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
    const failure = new Error(body?.error || body?.message || body?.code || `HTTP ${response.status}`);
    failure.status = response.status;
    failure.code = body?.code;
    failure.detail = body?.error || "";
    throw failure;
  }
  return body;
}

function stateNode() { return $("#state"); }

function showState(kind, title, hint = "") {
  const node = stateNode();
  if (!node) return;
  node.innerHTML = UI.stateCard
    ? UI.stateCard({ kind, title, hint })
    : `<div class="au-state au-${kind}"><h3>${esc(title)}</h3></div>`;
}

function clearState() { const node = stateNode(); if (node) node.innerHTML = ""; }

/* ------------------------------------------------------------ 视图切换 */
function setView(view) {
  state.view = view;
  $$("#rail button").forEach((button) => button.classList.toggle("active", button.dataset.view === view));
  $$(".view").forEach((section) => section.classList.toggle("active", section.id === `view-${view}`));
  render();
}

function render() {
  if (!state.token) {
    showState("warn", "尚未连接运营台", "在右上角填入与官网后台共用的 ADMIN_TOKEN，然后点“连接”。");
    return;
  }
  clearState();
  if (state.view === "overview") renderOverview();
  if (state.view === "models") renderModels();
  if (state.view === "plans") renderPlans();
  if (state.view === "packs") renderPacks();
  if (state.view === "orders") renderOrders();
}

async function loadAll() {
  const [overview, models, plans, packs, orders] = await Promise.all([
    api("/overview"), api("/models"), api("/plans"), api("/packs"), api("/orders?limit=100"),
  ]);
  state.overview = overview;
  state.models = models.data || [];
  state.plans = plans.data || [];
  state.rights = plans.rights || [];
  state.packs = packs.data || [];
  state.orders = orders.data || [];
  render();
}

/* ------------------------------------------------------------ 概览 */
function renderOverview() {
  const data = state.overview || {};
  $("#overview-kpis").innerHTML = [
    ["对外模型", fmtInt(data.models_published), `${fmtInt(data.models_total)} 个在目录里`],
    ["在售订阅", fmtInt(data.plans_active), "档位与权益"],
    ["在售 Token 包", fmtInt(data.packs_active), "预付额度商品"],
    ["累计发放", money(data.revenue_minor), `${tokenText(data.tokens_issued)} tokens`],
  ].map(([label, value, note]) => `
    <div class="kpi"><b>${esc(value)}</b><span>${esc(label)}</span><small>${esc(note)}</small></div>
  `).join("");

  const routable = data.routable_models || [];
  const published = state.models.filter((item) => item.status === "published");
  const ids = new Set(state.models.map((item) => item.id));
  const chips = routable.length
    ? routable.map((id) => `<span class="chip${ids.has(id) ? "" : " missing"}">${esc(id)}${ids.has(id) ? "" : " · 未收录"}</span>`).join("")
    : `<span class="chip missing">暂无渠道模型</span>`;
  $("#routable-models").innerHTML = chips;

  const checks = [
    [published.length > 0, "至少一个模型处于“已发布”", "客户端才会在 /v1/models 看到它"],
    [routable.length > 0, "至少一个模型可路由", "需要在网关控制台配置渠道"],
    [state.plans.some((plan) => plan.active), "至少一个订阅档在售", "官网权益矩阵依赖它"],
    [state.packs.some((pack) => pack.active), "至少一个 Token 商品在售", "官网商店与发放都依赖它"],
    [state.orders.length > 0, "已有发放记录", "首笔发放后可对账"],
  ];
  $("#launch-checklist").innerHTML = checks
    .map(([ok, title, hint]) => `<li class="${ok ? "ok" : ""}"><div><strong>${esc(title)}</strong><br><span class="hint">${esc(hint)}</span></div></li>`)
    .join("");
}

/* ------------------------------------------------------------ 模型身份 */
function stageTag(stage) {
  const map = { preview: "warn", ga: "accent", stable: "ok", deprecated: "bad", retired: "bad" };
  return `<span class="tag ${map[stage] || ""}">${esc(stage)}</span>`;
}

function statusTag(status) {
  const map = { published: "ok", draft: "warn", hidden: "" };
  const text = { published: "已发布", draft: "草稿", hidden: "已下线" };
  return `<span class="tag ${map[status] || ""}">${text[status] || esc(status)}</span>`;
}

function renderModels() {
  const body = $("#model-table tbody");
  if (!state.models.length) {
    body.innerHTML = `<tr><td colspan="8"><p class="hint">还没有模型。点“从渠道同步”把网关里的模型收进来，或新建一个。</p></td></tr>`;
    return;
  }
  body.innerHTML = state.models.map((model) => `
    <tr>
      <td class="mono"><strong>${esc(model.id)}</strong>${model.routable ? "" : `<br><span class="tag warn">未路由</span>`}</td>
      <td><strong>${esc(model.display_name)}</strong><br><span class="hint">${esc(model.family || "—")} · ${esc(model.vendor)}</span></td>
      <td class="mono">${esc(model.version || "—")}</td>
      <td>${stageTag(model.release_stage)}</td>
      <td class="mono">${tokenText(model.context_window)}</td>
      <td class="mono">${micros(model.pricing.input_micros_per_mtok)} / ${micros(model.pricing.output_micros_per_mtok)}</td>
      <td>${statusTag(model.status)}</td>
      <td>
        <div class="view-actions">
          <button class="btn small" type="button" data-edit-model="${esc(model.id)}">编辑</button>
          <button class="btn small ghost" type="button" data-alias-model="${esc(model.id)}">别名</button>
          <button class="btn small ${model.status === "published" ? "ghost" : "primary"}" type="button"
            data-toggle-model="${esc(model.id)}" data-next="${model.status === "published" ? "hidden" : "published"}">
            ${model.status === "published" ? "下线" : "发布"}
          </button>
        </div>
      </td>
    </tr>
  `).join("");
}

function modelForm(model = {}) {
  const price = (value) => (Number(value || 0) / 1_000_000).toFixed(2);
  const caps = (model.capabilities || []).join(", ");
  const highlights = (model.highlights || []).join("\n");
  return `
    <div class="form-grid">
      <label class="field"><span>模型 ID</span>
        <input name="id" value="${esc(model.id || "")}" ${model.id ? "disabled" : ""} placeholder="marguerite-m2" required>
      </label>
      <label class="field"><span>对外展示名</span>
        <input name="display_name" value="${esc(model.display_name || "")}" placeholder="Marguerite M2" required>
      </label>
      <label class="field"><span>家族</span><input name="family" value="${esc(model.family || "")}" placeholder="M / R / V"></label>
      <label class="field"><span>对外版本号</span><input name="version" value="${esc(model.version || "")}" placeholder="2026.11" required></label>
      <label class="field"><span>发布阶段</span>
        <select name="release_stage">
          ${["preview", "ga", "stable", "deprecated", "retired"].map((stage) =>
            `<option value="${stage}" ${model.release_stage === stage ? "selected" : ""}>${stage}</option>`).join("")}
        </select>
      </label>
      <label class="field"><span>状态</span>
        <select name="status">
          ${[["draft", "草稿"], ["published", "已发布"], ["hidden", "已下线"]].map(([value, label]) =>
            `<option value="${value}" ${model.status === value ? "selected" : ""}>${label}</option>`).join("")}
        </select>
      </label>
      <label class="field"><span>上下文窗口 (tokens)</span><input name="context_window" type="number" min="1024" value="${esc(model.context_window || 32768)}"></label>
      <label class="field"><span>最大输出 (tokens)</span><input name="max_output" type="number" min="128" value="${esc(model.max_output || 4096)}"></label>
      <label class="field"><span>输入价（元 / 百万 token）</span><input name="price_input" type="number" min="0" step="0.01" value="${price(model.pricing?.input_micros_per_mtok)}"></label>
      <label class="field"><span>输出价（元 / 百万 token）</span><input name="price_output" type="number" min="0" step="0.01" value="${price(model.pricing?.output_micros_per_mtok)}"></label>
      <label class="field"><span>缓存命中价（元 / 百万 token）</span><input name="price_cached" type="number" min="0" step="0.01" value="${price(model.pricing?.cached_input_micros_per_mtok)}"></label>
      <label class="field"><span>排序</span><input name="sort_order" type="number" min="0" value="${esc(model.sort_order ?? 100)}"></label>
      <label class="field full"><span>能力标签（逗号分隔）</span><input name="capabilities" value="${esc(caps)}" placeholder="stream, tools, json, vision"></label>
      <label class="field full"><span>一句话描述</span><textarea name="summary" rows="2">${esc(model.summary || "")}</textarea></label>
      <label class="field full"><span>卖点（每行一条）</span><textarea name="highlights" rows="3">${esc(highlights)}</textarea></label>
      <label class="field full"><span>可见授权档（逗号分隔，留空表示不限）</span>
        <input name="tier_ids" value="${esc((model.tier_ids || []).join(", "))}" placeholder="professional, small_organization, enterprise">
      </label>
    </div>
    <p class="hint">价格填 0 表示沿用渠道配置；填了正数则由本目录统一对外计价。</p>
  `;
}

function parseModelForm(form) {
  const data = new FormData(form);
  const yuan = (value) => Math.round(Number(value || 0) * 1_000_000);
  return {
    id: String(data.get("id") || "").trim(),
    display_name: String(data.get("display_name") || "").trim(),
    family: String(data.get("family") || "").trim(),
    version: String(data.get("version") || "").trim(),
    release_stage: String(data.get("release_stage") || "ga"),
    status: String(data.get("status") || "draft"),
    context_window: Number(data.get("context_window") || 32768),
    max_output: Number(data.get("max_output") || 4096),
    pricing: {
      input_micros_per_mtok: yuan(data.get("price_input")),
      output_micros_per_mtok: yuan(data.get("price_output")),
      cached_input_micros_per_mtok: yuan(data.get("price_cached")),
    },
    sort_order: Number(data.get("sort_order") || 100),
    capabilities: String(data.get("capabilities") || "").split(",").map((item) => item.trim()).filter(Boolean),
    summary: String(data.get("summary") || "").trim(),
    highlights: String(data.get("highlights") || "").split("\n").map((item) => item.trim()).filter(Boolean),
    tier_ids: String(data.get("tier_ids") || "").split(",").map((item) => item.trim()).filter(Boolean),
  };
}

function openDialog(title, html, onSubmit) {
  const dialog = $("#dialog");
  $("#dialog-title").textContent = title;
  $("#dialog-body").innerHTML = html;
  state.pending = onSubmit;
  dialog.showModal();
}

function closeDialog() {
  const dialog = $("#dialog");
  state.pending = null;
  if (dialog.open) dialog.close();
}

async function submitDialog(event) {
  event.preventDefault();
  if (!state.pending) return;
  const button = $("#dialog-form button[type=submit]");
  button.disabled = true;
  try {
    await state.pending(new FormData($("#dialog-form")));
    closeDialog();
    await refreshAll();
  } catch (error) {
    const info = UI.errorInfo ? UI.errorInfo(error) : { title: error.message };
    toast(info.title, true);
  } finally {
    button.disabled = false;
  }
}

/* ------------------------------------------------------------ 订阅权益 */
function renderPlans() {
  const grid = $("#plan-grid");
  if (!state.plans.length) {
    grid.innerHTML = `<p class="hint">还没有订阅档。检查数据库初始化。</p>`;
    return;
  }
  const rightName = new Map(state.rights.map((item) => [item.key, item.name]));
  grid.innerHTML = state.plans.map((plan) => {
    const price = plan.price.monthly_minor > 0
      ? `<div class="plan-price">${money(plan.price.monthly_minor)}<small> / 月</small></div>`
      : `<div class="plan-price">${plan.code === "free" ? "免费" : "按需报价"}<small>${plan.code === "free" ? "" : " · 年付另议"}</small></div>`;
    return `
      <article class="plan-card ${plan.highlight ? "highlight" : ""}">
        <header>
          <div>
            <h3>${esc(plan.name)} ${plan.badge ? `<span class="tag accent">${esc(plan.badge)}</span>` : ""}</h3>
            <p class="tagline">${esc(plan.tagline)}</p>
          </div>
          <span class="tag ${plan.active ? "ok" : "bad"}">${plan.active ? "在售" : "停售"}</span>
        </header>
        ${price}
        <dl class="plan-specs">
          <div><dt>月度额度</dt><dd>${plan.token_quota ? tokenText(plan.token_quota) : "—"}</dd></div>
          <div><dt>RPM</dt><dd>${plan.rpm ? fmtInt(plan.rpm) : "—"}</dd></div>
          <div><dt>并发</dt><dd>${plan.concurrency || "—"}</dd></div>
          <div><dt>席位</dt><dd>${plan.seats || 1}</dd></div>
          <div><dt>密钥上限</dt><dd>${plan.key_limit < 0 ? "不限" : plan.key_limit || "—"}</dd></div>
          <div><dt>模型范围</dt><dd>${(plan.model_ids || []).includes("*") ? "全部" : (plan.model_ids || []).length || "—"}</dd></div>
        </dl>
        <div class="rights-list">
          ${(plan.rights || []).map((key) => `<span class="right-pill" title="${esc(key)}">${esc(rightName.get(key) || key)}</span>`).join("")}
        </div>
        <div><button class="btn small" type="button" data-edit-plan="${esc(plan.code)}">编辑档位与权益</button></div>
      </article>
    `;
  }).join("");
}

function planForm(plan) {
  const groups = {};
  state.rights.forEach((right) => {
    groups[right.category] = groups[right.category] || [];
    groups[right.category].push(right);
  });
  const chosen = new Set(plan.rights || []);
  const categoryLabel = { workbench: "工作台能力", cloud: "云端能力", market: "市场", support: "支持", governance: "治理" };
  const rightsHtml = Object.entries(groups).map(([category, items]) => `
    <div class="full">
      <p class="group-title">${esc(categoryLabel[category] || category)}</p>
      <div class="checks">
        ${items.map((right) => `
          <label title="${esc(right.description)}">
            <input type="checkbox" name="rights" value="${esc(right.key)}" ${chosen.has(right.key) ? "checked" : ""}>
            <span><strong>${esc(right.name)}</strong><br><span class="hint">${esc(right.key)}</span></span>
          </label>
        `).join("")}
      </div>
    </div>
  `).join("");
  return `
    <div class="form-grid">
      <label class="field"><span>档位名</span><input name="name" value="${esc(plan.name)}" required></label>
      <label class="field"><span>一句话定位</span><input name="tagline" value="${esc(plan.tagline)}"></label>
      <label class="field"><span>月付（元）</span><input name="monthly" type="number" min="0" step="0.01" value="${(plan.price.monthly_minor / 100).toFixed(2)}"></label>
      <label class="field"><span>年付（元）</span><input name="yearly" type="number" min="0" step="0.01" value="${(plan.price.yearly_minor / 100).toFixed(2)}"></label>
      <label class="field"><span>月度 token 额度</span><input name="token_quota" type="number" min="0" value="${plan.token_quota}"></label>
      <label class="field"><span>RPM</span><input name="rpm" type="number" min="0" value="${plan.rpm}"></label>
      <label class="field"><span>并发</span><input name="concurrency" type="number" min="0" value="${plan.concurrency}"></label>
      <label class="field"><span>席位</span><input name="seats" type="number" min="1" value="${plan.seats}"></label>
      <label class="field"><span>密钥上限（-1 不限）</span><input name="key_limit" type="number" value="${plan.key_limit}"></label>
      <label class="field"><span>角标</span><input name="badge" value="${esc(plan.badge)}"></label>
      <label class="field"><span>排序</span><input name="sort_order" type="number" min="0" value="${plan.sort_order}"></label>
      <label class="field"><span>在售</span>
        <select name="active"><option value="1" ${plan.active ? "selected" : ""}>在售</option><option value="0" ${plan.active ? "" : "selected"}>停售</option></select>
      </label>
      <label class="field full"><span>可用模型（逗号分隔，* 表示全部）</span>
        <input name="model_ids" value="${esc((plan.model_ids || []).join(", "))}">
      </label>
      ${rightsHtml}
    </div>
  `;
}

/* ------------------------------------------------------------ Token 商品 */
function renderPacks() {
  const body = $("#pack-table tbody");
  if (!state.packs.length) {
    body.innerHTML = `<tr><td colspan="7"><p class="hint">还没有 Token 商品。</p></td></tr>`;
    return;
  }
  body.innerHTML = state.packs.map((pack) => `
    <tr>
      <td><strong>${esc(pack.name)}</strong> ${pack.badge ? `<span class="tag accent">${esc(pack.badge)}</span>` : ""}<br><span class="hint">${esc(pack.subtitle)}</span></td>
      <td class="mono">${tokenText(pack.total_tokens)}<br><span class="hint">${pack.bonus_tokens ? `含赠 ${tokenText(pack.bonus_tokens)}` : ""}</span></td>
      <td class="mono">${money(pack.price_minor)}</td>
      <td class="mono">${pack.unit_price_micros_per_mtok ? `${(pack.unit_price_micros_per_mtok / 1_000_000).toFixed(2)} 元/M` : "—"}</td>
      <td>${pack.scope === "organization" ? "组织" : pack.scope === "all" ? "不限" : "个人"}</td>
      <td><span class="tag ${pack.active ? "ok" : "bad"}">${pack.active ? "在售" : "下架"}</span></td>
      <td>
        <div class="view-actions">
          <button class="btn small" type="button" data-edit-pack="${esc(pack.id)}">编辑</button>
          <button class="btn small primary" type="button" data-issue-pack="${esc(pack.id)}">发放</button>
        </div>
      </td>
    </tr>
  `).join("");
}

function packForm(pack = {}) {
  return `
    <div class="form-grid">
      <label class="field"><span>商品 ID</span><input name="id" value="${esc(pack.id || "")}" ${pack.id ? "disabled" : ""} placeholder="pack_standard" required></label>
      <label class="field"><span>商品名</span><input name="name" value="${esc(pack.name || "")}" required></label>
      <label class="field"><span>副标题</span><input name="subtitle" value="${esc(pack.subtitle || "")}"></label>
      <label class="field"><span>角标</span><input name="badge" value="${esc(pack.badge || "")}" placeholder="省 15%"></label>
      <label class="field"><span>额度（token）</span><input name="tokens" type="number" min="1" value="${esc(pack.tokens || 10000000)}"></label>
      <label class="field"><span>赠送额度（token）</span><input name="bonus_tokens" type="number" min="0" value="${esc(pack.bonus_tokens || 0)}"></label>
      <label class="field"><span>售价（元）</span><input name="price" type="number" min="0" step="0.01" value="${((pack.price_minor || 0) / 100).toFixed(2)}"></label>
      <label class="field"><span>有效期（天）</span><input name="validity_days" type="number" min="1" value="${esc(pack.validity_days || 365)}"></label>
      <label class="field"><span>适用范围</span>
        <select name="scope">
          ${[["individual", "个人"], ["organization", "组织"], ["all", "不限"]].map(([value, label]) =>
            `<option value="${value}" ${pack.scope === value ? "selected" : ""}>${label}</option>`).join("")}
        </select>
      </label>
      <label class="field"><span>排序</span><input name="sort_order" type="number" min="0" value="${esc(pack.sort_order ?? 100)}"></label>
      <label class="field full"><span>卖点（每行一条）</span><textarea name="perks" rows="3">${esc((pack.perks || []).join("\n"))}</textarea></label>
      <label class="field"><span>状态</span>
        <select name="active"><option value="1" ${pack.active !== false ? "selected" : ""}>在售</option><option value="0" ${pack.active === false ? "selected" : ""}>下架</option></select>
      </label>
    </div>
    <p class="hint">入库的是 token 数量，不是金额；发放时写入组织当期 token 余额并留发放单。</p>
  `;
}

/* ------------------------------------------------------------ 发放记录 */
function renderOrders() {
  const body = $("#order-table tbody");
  if (!state.orders.length) {
    body.innerHTML = `<tr><td colspan="7"><p class="hint">还没有发放记录。到“Token 商品”里点“发放”。</p></td></tr>`;
    return;
  }
  body.innerHTML = state.orders.map((order) => `
    <tr>
      <td class="mono">${new Date(order.created_at_ms).toLocaleString("zh-CN")}</td>
      <td class="mono">${esc(order.org_id)}</td>
      <td class="mono">${esc(order.pack_id)}</td>
      <td class="mono">${tokenText(order.tokens + order.bonus_tokens)}</td>
      <td class="mono">${money(order.price_minor)}</td>
      <td>${esc(order.issued_by)}</td>
      <td><span class="tag ${order.status === "issued" ? "ok" : "bad"}">${order.status === "issued" ? "已发放" : "已作废"}</span></td>
    </tr>
  `).join("");
}

/* ------------------------------------------------------------ 绑定 */
function bind() {
  $("#rail").addEventListener("click", (event) => {
    const button = event.target.closest("button[data-view]");
    if (button) setView(button.dataset.view);
  });

  $("#connect").addEventListener("click", async () => {
    const token = $("#admin-token").value.trim();
    if (!token) { toast("请先填写管理员 Token", true); return; }
    state.token = token;
    sessionStorage.setItem("mgc.admin", token);
    try { await loadAll(); toast("已连接"); }
    catch (error) { showState("error", error.message); }
  });

  $("#admin-token").addEventListener("keydown", (event) => {
    if (event.key === "Enter") $("#connect").click();
  });

  document.addEventListener("click", async (event) => {
    const target = event.target.closest("button");
    if (!target) return;

    if (target.matches("[data-refresh]")) { await loadAll(); return; }

    if (target.id === "new-model") {
      openDialog("新建模型", modelForm(), async (data) => {
        await api("/models", { method: "POST", body: JSON.stringify(parseModelForm($("#dialog-form"))) });
        toast("模型已创建");
      });
      return;
    }

    if (target.id === "sync-models") {
      try {
        const result = await api("/models/sync", { method: "POST" });
        toast(result.created?.length ? `已收录 ${result.created.length} 个模型（草稿）` : "没有新的渠道模型");
        await loadAll();
      } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      return;
    }

    if (target.dataset.editModel) {
      const model = state.models.find((item) => item.id === target.dataset.editModel);
      if (!model) return;
      openDialog(`编辑 ${model.id}`, modelForm(model), async () => {
        await api(`/models/${encodeURIComponent(model.id)}`, {
          method: "PUT", body: JSON.stringify(parseModelForm($("#dialog-form"))),
        });
        toast("已保存");
      });
      return;
    }

    if (target.dataset.toggleModel) {
      try {
        await api(`/models/${encodeURIComponent(target.dataset.toggleModel)}/status`, {
          method: "POST", body: JSON.stringify({ status: target.dataset.next }),
        });
        toast(target.dataset.next === "published" ? "已发布" : "已下线");
        await loadAll();
      } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      return;
    }

    if (target.dataset.aliasModel) {
      const model = state.models.find((item) => item.id === target.dataset.aliasModel);
      if (!model) return;
      const rows = (model.aliases || []).map((item) => `
        <tr><td class="mono">${esc(item.alias)}</td><td>${esc(item.note)}</td>
        <td><button class="btn small danger" type="button" data-drop-alias="${esc(item.alias)}">删除</button></td></tr>
      `).join("");
      openDialog(`别名 · ${model.id}`, `
        <p class="hint">别名让客户端可以用旧名调用，但回包仍然只出现 <code>${esc(model.id)}</code>。</p>
        <label class="field"><span>新增别名</span><input name="alias" placeholder="gpt-4o-mini"></label>
      `, async (data) => {
        const alias = String(data.get("alias") || "").trim();
        if (!alias) { toast("请填写别名", true); throw new Error("请填写别名"); }
        await api(`/models/${encodeURIComponent(model.id)}/aliases`, {
          method: "POST", body: JSON.stringify({ alias }),
        });
        toast("别名已添加");
      });
      state.aliasModelId = model.id;
      const body = $("#dialog-body");
      body.insertAdjacentHTML("beforeend", `<table><thead><tr><th>别名</th><th>备注</th><th></th></tr></thead><tbody>${rows || `<tr><td colspan="3" class="hint">暂无别名</td></tr>`}</tbody></table>`);
      return;
    }

    if (target.dataset.editPlan) {
      const plan = state.plans.find((item) => item.code === target.dataset.editPlan);
      if (!plan) return;
      openDialog(`编辑订阅档 · ${plan.name}`, planForm(plan), async (data) => {
        const payload = {
          name: String(data.get("name") || "").trim(),
          tagline: String(data.get("tagline") || "").trim(),
          monthly_price_minor: Math.round(Number(data.get("monthly") || 0) * 100),
          yearly_price_minor: Math.round(Number(data.get("yearly") || 0) * 100),
          token_quota: Number(data.get("token_quota") || ZERO),
          rpm: Number(data.get("rpm") || ZERO),
          concurrency: Number(data.get("concurrency") || ZERO),
          seats: Number(data.get("seats") || DEFAULT_SEATS),
          key_limit: Number(data.get("key_limit") || ZERO),
          badge: String(data.get("badge") || "").trim(),
          sort_order: Number(data.get("sort_order") || DEFAULT_SORT_ORDER),
          active: data.get("active") === "1",
          model_ids: String(data.get("model_ids") || "").split(",").map((item) => item.trim()).filter(Boolean),
          rights: data.getAll("rights"),
        };
        await api(`/plans/${encodeURIComponent(plan.code)}`, { method: "PUT", body: JSON.stringify(payload) });
        toast("档位已更新");
      });
      return;
    }

    if (target.id === "new-pack") {
      openDialog("新建 Token 商品", packForm(), async () => {
        const data = new FormData($("#dialog-form"));
        const payload = {
          id: String(data.get("id") || "").trim(),
          name: String(data.get("name") || "").trim(),
          subtitle: String(data.get("subtitle") || "").trim(),
          badge: String(data.get("badge") || "").trim(),
          tokens: Number(data.get("tokens") || 0),
          bonus_tokens: Number(data.get("bonus_tokens") || 0),
          price_minor: Math.round(Number(data.get("price") || 0) * 100),
          validity_days: Number(data.get("validity_days") || 365),
          scope: String(data.get("scope") || "individual"),
          sort_order: Number(data.get("sort_order") || 100),
          perks: String(data.get("perks") || "").split("\n").map((item) => item.trim()).filter(Boolean),
          active: data.get("active") === "1",
        };
        await api("/packs", { method: "POST", body: JSON.stringify(payload) });
        toast("商品已创建");
      });
      return;
    }

    if (target.dataset.editPack) {
      const pack = state.packs.find((item) => item.id === target.dataset.editPack);
      if (!pack) return;
      openDialog(`编辑商品 · ${pack.name}`, packForm(pack), async () => {
        const data = new FormData($("#dialog-form"));
        const payload = {
          name: String(data.get("name") || "").trim(),
          subtitle: String(data.get("subtitle") || "").trim(),
          badge: String(data.get("badge") || "").trim(),
          tokens: Number(data.get("tokens") || 0),
          bonus_tokens: Number(data.get("bonus_tokens") || 0),
          price_minor: Math.round(Number(data.get("price") || 0) * 100),
          validity_days: Number(data.get("validity_days") || 365),
          scope: String(data.get("scope") || "individual"),
          sort_order: Number(data.get("sort_order") || 100),
          perks: String(data.get("perks") || "").split("\n").map((item) => item.trim()).filter(Boolean),
          active: data.get("active") === "1",
        };
        await api(`/packs/${encodeURIComponent(pack.id)}`, { method: "PUT", body: JSON.stringify(payload) });
        toast("商品已更新");
      });
      return;
    }

    if (target.dataset.issuePack) {
      const pack = state.packs.find((item) => item.id === target.dataset.issuePack);
      if (!pack) return;
      openDialog(`发放 · ${pack.name}`, `
        <p class="hint">发放会把 ${tokenText(pack.total_tokens)} tokens 写入组织当期余额，并生成一条发放单。</p>
        <div class="form-grid">
          <label class="field full"><span>组织 ID</span><input name="org_id" placeholder="org_..." required></label>
          <label class="field full"><span>幂等键（可留空）</span><input name="idempotency_key" placeholder="同键重复提交不会重复加额度"></label>
          <label class="field full"><span>备注</span><input name="note" placeholder="合同号 / 工单号"></label>
        </div>
      `, async (data) => {
        const result = await api(`/packs/${encodeURIComponent(pack.id)}/issue`, {
          method: "POST",
          body: JSON.stringify({
            org_id: String(data.get("org_id") || "").trim(),
            idempotency_key: String(data.get("idempotency_key") || "").trim(),
            note: String(data.get("note") || "").trim(),
          }),
        });
        toast(result.duplicate ? "幂等命中：没有重复发放" : `已发放 ${tokenText(pack.total_tokens)} tokens`);
      });
      return;
    }
  });

  $("#dialog").addEventListener("click", async (event) => {
    if (event.target.closest("[data-close]")) closeDialog();
    const drop = event.target.closest("[data-drop-alias]");
    if (!drop) return;
    try {
      await api(`/aliases/${encodeURIComponent(drop.dataset.dropAlias)}`, { method: "DELETE" });
      toast("别名已删除");
      closeDialog();
      await loadAll();
    } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  });
  $("#dialog-form").addEventListener("submit", submitDialog);
}

async function refreshAll() {
  try { await loadAll(); }
  catch (error) {
    const info = UI.errorInfo ? UI.errorInfo(error) : { title: error.message, hint: "" };
    showState("error", info.title, info.hint);
  }
}

function boot() {
  bind();
  if (state.token) {
    $("#admin-token").value = state.token;
    loadAll().catch(() => {});
  } else {
    showState("warn", "尚未连接运营台", "填入 ADMIN_TOKEN 后点“连接”。");
  }
}

boot();
