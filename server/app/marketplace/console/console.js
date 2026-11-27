(function () {
  "use strict";

  const state = { token: sessionStorage.getItem("mktAdminToken") || "", products: [], summary: null };

  const STATUS_LABEL = {
    draft: "草稿", pending_review: "待审", approved: "已通过",
    rejected: "已驳回", published: "已上架", delisted: "已下架",
  };
  const STATUS_CLASS = {
    draft: "", pending_review: "warn", approved: "accent",
    rejected: "bad", published: "ok", delisted: "bad",
  };
  const SLOT_LABEL = {
    skill: "Skill", tool: "Tool", mcp: "MCP", agent: "智能体",
    agent_team: "智能体团队", connector: "连接器", theme: "主题",
    desktop_build: "二开桌面端", desktop_source: "二开桌面端·全解源码",
  };
  const ACTION_LABEL = {
    submit: "提交审核", approve: "审核通过", reject: "驳回", publish: "上架",
    delist: "下架", appeal_accept: "申诉通过", appeal_deny: "申诉驳回",
  };
  const ORDER_STATUS = {
    paid: "已支付", refunded: "已退款", pending: "待支付",
    failed: "支付失败", cancelled: "已取消",
  };

  const $ = (selector) => document.querySelector(selector);
  const $$ = (selector) => Array.from(document.querySelectorAll(selector));
  const UI = window.AdminUI || {};

  function fmtInt(value) {
    const number = Number(value);
    return Number.isFinite(number) ? number.toLocaleString("zh-CN") : "—";
  }

  function escapeHtml(value) {
    return String(value == null ? "" : value)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;").replace(/'/g, "&#39;");
  }

  function money(cents) {
    return (Number(cents || 0) / 100).toFixed(2);
  }

  function toast(message, bad) {
    let node = $(".toast");
    if (!node) {
      node = document.createElement("div");
      node.className = "toast";
      document.body.appendChild(node);
    }
    node.textContent = message;
    node.className = "toast show" + (bad ? " bad" : "");
    clearTimeout(node._timer);
    node._timer = setTimeout(() => { node.className = "toast"; }, 3200);
  }

  async function api(path, options) {
    const opts = options || {};
    const headers = { Authorization: "Bearer " + state.token };
    if (opts.body !== undefined) headers["Content-Type"] = "application/json";
    let response;
    try {
      response = await fetch(path, {
        method: opts.method || "GET",
        headers,
        body: opts.body !== undefined ? JSON.stringify(opts.body) : undefined,
      });
    } catch (error) {
      const failure = new Error("网络请求失败");
      failure.network = true;
      throw failure;
    }
    let data = null;
    try { data = await response.json(); } catch (error) { data = null; }
    if (!response.ok) {
      const message = (data && (data.error || data.detail)) || ("HTTP " + response.status);
      const failure = new Error(message);
      failure.code = data && data.code;
      failure.status = response.status;
      failure.detail = (data && (data.detail || data.error)) || "";
      throw failure;
    }
    return data;
  }

  function showError(tab, error) {
    const node = $("#state-" + tab);
    if (!node) return;
    const info = UI.errorInfo ? UI.errorInfo(error) : { title: error.message, hint: "", detail: "" };
    node.innerHTML = UI.stateCard
      ? UI.stateCard({ kind: "error", title: info.title, hint: info.hint, detail: info.detail,
          actions: [{ id: "retry", label: "重试" }] })
      : `<div class="au-state au-error"><h3>${escapeHtml(info.title)}</h3></div>`;
    node.querySelector('[data-au-action="retry"]')?.addEventListener("click", () => openTab(tab));
  }

  function showDisconnected(tab) {
    const node = $("#state-" + tab);
    if (!node) return;
    node.innerHTML = UI.stateCard
      ? UI.stateCard({ kind: "warn", title: "尚未连接市场后台",
          hint: "在右上角填写管理令牌（与网关、官网后台共用 ADMIN_TOKEN），点“连接”后加载数据。",
          actions: [{ id: "focus-token", label: "去填写管理令牌" }] })
      : "";
    node.querySelector('[data-au-action="focus-token"]')?.addEventListener("click", () => $("#admin-token").focus());
  }

  async function runView(tab, task) {
    const node = $("#state-" + tab);
    if (node) node.innerHTML = "";
    if (!state.token) {
      showDisconnected(tab);
      if (tab === "queue") { $("#queue-kpis").innerHTML = ""; $("#queue-list").innerHTML = ""; }
      if (tab === "orders") $("#order-kpis").innerHTML = "";
      return;
    }
    try { await task(); }
    catch (error) { showError(tab, error); }
  }

  // ------------------------------------------------------------------ tabs
  function openTab(tab) {
    if (tab === "queue") return runView("queue", async () => { await loadSummary(); await loadQueue(); });
    if (tab === "products") return runView("products", loadProducts);
    if (tab === "appeals") return runView("appeals", loadAppeals);
    if (tab === "orders") return runView("orders", loadOrders);
    if (tab === "ops") return runView("ops", loadOps);
    return Promise.resolve();
  }

  $$("#rail button").forEach((button) => {
    button.addEventListener("click", () => {
      $$("#rail button").forEach((item) => item.classList.toggle("active", item === button));
      $$(".view").forEach((view) => view.classList.toggle("active", view.id === "view-" + button.dataset.tab));
      openTab(button.dataset.tab);
    });
  });

  // ------------------------------------------------------------------ summary
  async function loadSummary() {
    const summary = await api("/api/market/admin/summary");
    state.summary = summary;
    $("#queue-kpis").innerHTML = [
      ["待审核", summary.pending_review],
      ["已上架", summary.published],
      ["已支付订单", summary.paid_orders],
      ["有效许可", summary.active_licenses],
      ["待处理申诉", summary.open_appeals],
    ].map((item) => `<div class="kpi"><b class="au-num">${fmtInt(item[1])}</b><span>${item[0]}</span></div>`).join("");
    return summary;
  }

  // ------------------------------------------------------------------ queue
  async function loadQueue() {
    const data = await api("/api/market/admin/queue?status=pending_review");
    const list = $("#queue-list");
    if (!data.items.length) {
      list.innerHTML = `<div class="card"><p class="hint">待审队列为空。上传者提交素材并通过材料校验后，会自动出现在这里；材料不全的商品不会提前进入队列。</p></div>`;
      return;
    }
    list.innerHTML = data.items.map((item) => {
      const product = item.product;
      const filed = new Set(item.materials.map((material) => material.kind));
      const chips = item.required_materials.map((kind) => {
        const ok = filed.has(kind);
        const label = { ip_proof: "权属证明", test_report: "自测报告", authorization_letter: "官方授权书", source_ownership: "源码授权" }[kind] || kind;
        return `<span class="badge ${ok ? "ok" : "bad"}">${ok ? "✓" : "✗"} ${label}</span>`;
      }).join("");
      return `
        <div class="card">
          <div class="card-head">
            <div>
              <h3>${escapeHtml(product.title)} <span class="badge accent">${escapeHtml(SLOT_LABEL[product.slot] || product.slot)}</span></h3>
              <div class="meta">
                <span>上传者：${escapeHtml(item.author.display_name)}（${escapeHtml(item.author.kind)}）</span>
                <span>版本：${escapeHtml(product.current_version || "-")}</span>
                <span>提交：${escapeHtml(product.submitted_at || "-")}</span>
                <span class="mono">${escapeHtml(product.id)}</span>
              </div>
              <div class="chips">${chips}</div>
            </div>
            <div class="actions">
              <button class="btn small" data-detail="${escapeHtml(product.id)}">详情</button>
              <button class="btn small danger" data-reject="${escapeHtml(product.id)}">驳回</button>
              <button class="btn small primary" data-approve="${escapeHtml(product.id)}">通过</button>
            </div>
          </div>
          ${product.summary ? `<div class="note">${escapeHtml(product.summary)}</div>` : ""}
        </div>`;
    }).join("");
    list.querySelectorAll("[data-detail]").forEach((node) => node.addEventListener("click", () => openDetail(node.dataset.detail)));
    list.querySelectorAll("[data-reject]").forEach((node) => node.addEventListener("click", () => openReview(node.dataset.reject, data.reason_codes, "reject")));
    list.querySelectorAll("[data-approve]").forEach((node) => node.addEventListener("click", () => openReview(node.dataset.approve, data.reason_codes, "approve")));
  }

  // ------------------------------------------------------------------ review dialog
  function openReview(productId, reasons, decision) {
    const approving = decision === "approve";
    $("#review-dialog").dataset.productId = productId;
    $("#review-dialog").dataset.decision = decision || "reject";
    $("#review-title").textContent = approving ? "通过商品" : "驳回商品";
    $("#review-hint").textContent = "";
    $("#review-body").innerHTML = `
      <p class="hint">${approving
        ? "通过后商品进入“已通过”，还需要在商品页单独上架；备注会写入审核事件。"
        : "驳回原因会直接展示给上传者，并进入复核与申诉流程。"}</p>
      <div class="form" style="margin-top:14px">
        ${approving ? "" : `<label>原因码
          <select id="reject-reason">${(reasons || []).map((item) => `<option value="${escapeHtml(item.code)}">${escapeHtml(item.label)}</option>`).join("") || '<option value="other">其他</option>'}</select>
        </label>`}
        <label>${approving ? "审核备注（可留空）" : "具体说明（至少 5 字）"}
          <textarea id="reject-note" rows="4" placeholder="${approving ? "例如：材料齐全，准予上架" : "指出缺失材料、风险点或不可用的具体表现"}"></textarea>
        </label>
      </div>`;
    $("#submit-reject").hidden = approving;
    $("#submit-approve").hidden = !approving;
    $("#review-dialog").showModal();
  }

  $("#close-review").addEventListener("click", () => $("#review-dialog").close());
  $("#submit-reject").addEventListener("click", async () => {
    const productId = $("#review-dialog").dataset.productId;
    const reason_code = $("#reject-reason").value;
    const note = $("#reject-note").value.trim();
    if (note.length < 5) { toast("驳回说明至少 5 字，上传者需要能据此整改", true); $("#reject-note").focus(); return; }
    try {
      await api(`/api/market/admin/products/${productId}/review`, {
        method: "POST", body: { decision: "reject", reason_code, note },
      });
      $("#review-dialog").close();
      toast("已驳回，原因对上传者可见");
      await loadSummary();
      await loadQueue();
    } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  });
  $("#submit-approve").addEventListener("click", async () => {
    const dialog = $("#review-dialog");
    const productId = dialog.dataset.productId;
    const note = $("#reject-note").value.trim();
    try {
      await api(`/api/market/admin/products/${productId}/review`, {
        method: "POST", body: { decision: "approve", reason_code: "", note },
      });
      dialog.close();
      toast("已通过，可在商品页上架");
      await loadSummary();
      await loadQueue();
      if ($("#view-products").classList.contains("active")) await loadProducts();
    } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  });

  // ------------------------------------------------------------------ products
  async function loadProducts() {
    const status = $("#product-status-filter").value;
    const data = await api("/api/market/admin/products" + (status ? "?status=" + encodeURIComponent(status) : ""));
    state.products = data.items;
    const body = $("#product-table tbody");
    if (!data.items.length) {
      const scope = status ? `状态为“${STATUS_LABEL[status] || status}”的` : "";
      body.innerHTML = `<tr><td colspan="7" class="hint">${scope}商品为空。${status ? "切换状态为“全部状态”可看其他商品。" : "上传者创建草稿并提交审核后，商品会出现在这里。"}</td></tr>`;
      return;
    }
    body.innerHTML = data.items.map((item) => {
      const product = item.product;
      const actions = [];
      if (product.status === "approved") actions.push(`<button class="btn small primary" data-publish="${escapeHtml(product.id)}">上架</button>`);
      if (product.status === "published" || product.status === "approved") actions.push(`<button class="btn small danger" data-delist="${escapeHtml(product.id)}">下架</button>`);
      actions.push(`<button class="btn small" data-detail="${escapeHtml(product.id)}">详情</button>`);
      return `<tr>
        <td><strong>${escapeHtml(product.title)}</strong><div class="mono">${escapeHtml(product.id)}</div></td>
        <td>${escapeHtml(SLOT_LABEL[product.slot] || product.slot)}</td>
        <td>${escapeHtml(item.author.display_name)}</td>
        <td><span class="badge ${STATUS_CLASS[product.status] || ""}">${escapeHtml(STATUS_LABEL[product.status] || product.status)}</span></td>
        <td>${escapeHtml(product.current_version || "-")}</td>
        <td class="mono">${escapeHtml(product.updated_at)}</td>
        <td><div class="actions">${actions.join("")}</div></td>
      </tr>`;
    }).join("");
    body.querySelectorAll("[data-detail]").forEach((node) => node.addEventListener("click", () => openDetail(node.dataset.detail)));
    body.querySelectorAll("[data-publish]").forEach((node) => node.addEventListener("click", () => publish(node.dataset.publish)));
    body.querySelectorAll("[data-delist]").forEach((node) => node.addEventListener("click", () => delist(node.dataset.delist)));
  }

  async function publish(productId) {
    if (!confirm("上架后商品会在公开市场可见并可被购买。继续上架？")) return;
    try {
      await api(`/api/market/admin/products/${productId}/publish`, { method: "POST" });
      toast("已上架");
      await loadSummary();
      await loadProducts();
    } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  }

  async function delist(productId) {
    const reason = window.prompt("下架原因（至少 5 字，会写入事件）", "权利人投诉，临时下架核查");
    if (reason === null) return;
    if (reason.trim().length < 5) { toast("下架原因至少 5 字", true); return; }
    try {
      await api(`/api/market/admin/products/${productId}/delist`, { method: "POST", body: { reason: reason.trim() } });
      toast("已下架");
      await loadSummary();
      await loadProducts();
    } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  }

  // ------------------------------------------------------------------ detail
  async function openDetail(productId) {
    try {
      const detail = await api(`/api/market/admin/products/${productId}`);
      const product = detail;
      const materials = (detail.materials || []).map((item) => `<li>${escapeHtml(item.label)} · ${escapeHtml(item.note || "无备注")} <span class="mono">${escapeHtml((item.sha256 || "").slice(0, 16))}…</span></li>`).join("") || "<li>未备案</li>";
      const events = (detail.review_events || []).map((item) => `<li>${escapeHtml(item.at)} · ${escapeHtml(ACTION_LABEL[item.action] || item.action)} · ${escapeHtml(item.reason || item.reason_code || "-")} ${item.note ? "· " + escapeHtml(item.note) : ""}</li>`).join("") || "<li>无</li>";
      const tiers = (detail.tiers || []).map((tier) => `<li>${escapeHtml(tier.name)} · ¥${money(tier.price_cents)} · 作者分成 ${(Number(tier.share_bps || 0) / 100).toFixed(1)}% · 模型 ${escapeHtml((tier.model_grants || []).join(", ") || "无")} · 赠品 ${(tier.perks || []).map((p) => escapeHtml(p.name) + "(" + (p.kind === "consumable" ? "消耗" : "权益") + ")").join("、") || "无"}</li>`).join("") || "<li>未配置档位</li>";
      const versions = (detail.versions || []).map((item) => `<li>${escapeHtml(item.version)} · ${escapeHtml(item.filename)} · ${(Number(item.size || 0) / 1024).toFixed(1)} KiB · <span class="mono">${escapeHtml((item.sha256 || "").slice(0, 16))}…</span></li>`).join("") || "<li>无版本</li>";
      $("#detail-title").textContent = product.title;
      $("#detail-body").innerHTML = `
        <div class="row"><b>商品 ID</b><span class="mono">${escapeHtml(product.id)}</span></div>
        <div class="row"><b>状态</b><span class="badge ${STATUS_CLASS[product.status] || ""}">${escapeHtml(STATUS_LABEL[product.status] || product.status)}</span></div>
        <div class="row"><b>上传者</b><span>${escapeHtml(product.author_name)}（${escapeHtml(product.author_id)}）</span></div>
        <div class="row"><b>品类</b><span>${escapeHtml(SLOT_LABEL[product.slot] || product.slot)}</span></div>
        <div class="row"><b>简介</b><span>${escapeHtml(product.summary || "-")}</span></div>
        <div class="row"><b>驳回原因</b><span>${escapeHtml(product.reject_reason || "无")} ${product.reject_note ? "· " + escapeHtml(product.reject_note) : ""}</span></div>
        <h4>版本</h4><ul>${versions}</ul>
        <h4>一次性备案材料</h4><ul>${materials}</ul>
        <h4>档位与赠品</h4><ul>${tiers}</ul>
        <h4>审核与申诉事件</h4><ul>${events}</ul>`;
      $("#detail-dialog").showModal();
    } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  }
  $("#close-detail").addEventListener("click", () => $("#detail-dialog").close());

  // ------------------------------------------------------------------ appeals
  async function loadAppeals() {
    const data = await api("/api/market/admin/appeals?status=open");
    const body = $("#appeal-table tbody");
    if (!data.items.length) {
      body.innerHTML = `<tr><td colspan="4" class="hint">没有待处理申诉。作者对驳回结果提出申诉后会出现在这里。</td></tr>`;
      return;
    }
    body.innerHTML = data.items.map((item) => `<tr>
      <td><strong>${escapeHtml(item.product_title)}</strong><div class="mono">${escapeHtml(item.product_id)}</div></td>
      <td><span class="au-clip wide" title="${escapeHtml(item.statement || "")}">${escapeHtml(item.statement || "—")}</span></td>
      <td class="mono">${escapeHtml(item.created_at)}</td>
      <td><div class="actions">
        <button class="btn small" data-appeal-deny="${escapeHtml(item.id)}">驳回</button>
        <button class="btn small primary" data-appeal-accept="${escapeHtml(item.id)}">通过</button>
      </div></td>
    </tr>`).join("");
    body.querySelectorAll("[data-appeal-accept]").forEach((node) => node.addEventListener("click", () => decideAppeal(node.dataset.appealAccept, "accept")));
    body.querySelectorAll("[data-appeal-deny]").forEach((node) => node.addEventListener("click", () => decideAppeal(node.dataset.appealDeny, "deny")));
  }

  async function decideAppeal(appealId, decision) {
    const note = window.prompt(decision === "accept" ? "通过说明（至少 5 字）" : "驳回说明（至少 5 字）", decision === "accept" ? "补充材料有效，退回待审" : "申诉理由不成立");
    if (note === null) return;
    if (note.trim().length < 5) { toast("处理说明至少 5 字，申诉方会看到", true); return; }
    try {
      await api(`/api/market/admin/appeals/${appealId}/decide`, { method: "POST", body: { decision, note: note.trim() } });
      toast("申诉已处理");
      await loadSummary();
      await loadAppeals();
    } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  }

  // ------------------------------------------------------------------ orders
  function orderFilters() {
    return {
      product_id: $("#filter-product").value.trim(),
      author_id: $("#filter-author").value.trim(),
      from: $("#filter-from").value.trim(),
      to: $("#filter-to").value.trim(),
    };
  }

  function settlementQuery() {
    const filters = orderFilters();
    const params = new URLSearchParams();
    Object.keys(filters).forEach((key) => { if (filters[key]) params.set(key, filters[key]); });
    const suffix = params.toString();
    return suffix ? "?" + suffix : "";
  }

  async function loadOrders() {
    const data = await api("/api/market/admin/settlement" + settlementQuery());
    $("#order-kpis").innerHTML = [
      ["订单数", fmtInt(data.totals.orders)],
      ["成交额（元）", "¥" + money(data.totals.gross_cents)],
      ["平台分成（元）", "¥" + money(data.totals.platform_fee_cents)],
      ["作者分成（元）", "¥" + money(data.totals.author_share_cents)],
    ].map((item) => `<div class="kpi"><b class="au-num">${escapeHtml(item[1])}</b><span>${item[0]}</span></div>`).join("");
    const body = $("#order-table tbody");
    if (!data.orders.length) {
      const filtered = orderFilters();
      const active = Object.values(filtered).some(Boolean);
      body.innerHTML = `<tr><td colspan="8" class="hint">${active ? "没有符合筛选条件的订单。清空商品 ID / 作者 ID / 时间范围后重试。" : "暂无市场订单。买家完成第一笔购买后出现在这里。"}</td></tr>`;
      return;
    }
    body.innerHTML = data.orders.map((item) => `<tr>
      <td><span class="mono">${escapeHtml(item.order_no)}</span><div class="mono">${escapeHtml(item.created_at)}</div></td>
      <td>${escapeHtml(item.product_title)}<div class="mono">${escapeHtml(item.product_id)}</div><div class="hint">作者：${escapeHtml(item.author_name)}</div></td>
      <td>${escapeHtml(item.buyer_email)}</td>
      <td>¥${money(item.amount_cents)}</td>
      <td>¥${money(item.platform_fee_cents)}</td>
      <td>¥${money(item.author_share_cents)}</td>
      <td><span class="badge ${item.status === "refunded" ? "bad" : item.status === "paid" ? "ok" : "warn"}">${escapeHtml(ORDER_STATUS[item.status] || item.status)}</span></td>
      <td>${item.status === "paid" ? `<button class="btn small danger" data-refund="${escapeHtml(item.order_id)}">退款</button>` : ""}</td>
    </tr>`).join("");
    body.querySelectorAll("[data-refund]").forEach((node) => node.addEventListener("click", () => refund(node.dataset.refund)));
  }

  async function refund(orderId) {
    const reason = window.prompt("退款原因", "用户申请退款");
    if (reason === null) return;
    if (!window.confirm("退款会写入逆向分账并吊销许可，确定继续？")) return;
    try {
      await api(`/api/market/admin/orders/${orderId}/refund`, { method: "POST", body: { reason } });
      toast("已退款并吊销许可");
      await loadSummary();
      await loadOrders();
    } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  }

  async function exportCsv() {
    try {
      const query = settlementQuery();
      const url = "/api/market/admin/settlement" + (query ? query + "&" : "?") + "format=csv";
      const response = await fetch(url, { headers: { Authorization: "Bearer " + state.token } });
      if (!response.ok) {
        const failure = new Error(`HTTP ${response.status}`);
        failure.status = response.status;
        throw failure;
      }
      const blob = await response.blob();
      const link = document.createElement("a");
      link.href = URL.createObjectURL(blob);
      link.download = "market-settlement.csv";
      link.click();
      URL.revokeObjectURL(link.href);
      toast("已导出 CSV");
    } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  }

  // ------------------------------------------------------------------ ops
  async function loadOps() {
    const data = await api("/api/market/admin/relay");
    const form = $("#relay-form");
    form.relay_enabled.checked = data.settings.relay_enabled;
    form.require_license.checked = data.settings.require_license;
    form.block_reverse_proxy.checked = data.settings.block_reverse_proxy;
    form.audit_only.checked = data.settings.audit_only;
    $("#relay-hint").textContent = data.settings.ownership_note;
    $("#relay-table tbody").innerHTML = data.channels.length ? data.channels.map((item) => `<tr>
      <td>${escapeHtml(item.label)}</td><td>${escapeHtml(item.region)}</td>
      <td class="mono">${escapeHtml(item.upstream_ref || "-")}</td>
      <td class="mono">${escapeHtml(item.credential_ref || "-")}</td>
      <td><span class="badge ${item.enabled ? "ok" : "bad"}">${item.enabled ? "启用" : "停用"}</span></td>
    </tr>`).join("") : `<tr><td colspan="5" class="hint">尚未登记上游渠道。用下方表单新增；中继来源必须由平台所有者提供，审核台不代填。</td></tr>`;
    const policy = await api("/api/market/admin/update-policy");
    const updateForm = $("#update-form");
    updateForm.min_client.value = policy.min_client;
    updateForm.hard_floor.value = policy.hard_floor;
    updateForm.deadline.value = policy.deadline || "";
    updateForm.policy_note.value = policy.policy_note || "";
  }

  $("#relay-form").addEventListener("submit", async (event) => {
    event.preventDefault();
    const form = event.target;
    try {
      await api("/api/market/admin/relay/settings", {
        method: "PUT",
        body: {
          relay_enabled: form.relay_enabled.checked,
          require_license: form.require_license.checked,
          block_reverse_proxy: form.block_reverse_proxy.checked,
          audit_only: form.audit_only.checked,
        },
      });
      toast("中继开关已保存");
    } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  });

  $("#update-form").addEventListener("submit", async (event) => {
    event.preventDefault();
    const form = event.target;
    try {
      await api("/api/market/admin/update-policy", {
        method: "PUT",
        body: {
          min_client: form.min_client.value.trim() || "0.0.0",
          hard_floor: form.hard_floor.value.trim() || "0.0.0",
          deadline: form.deadline.value.trim() || null,
          policy_note: form.policy_note.value.trim(),
        },
      });
      toast("更新门槛已保存");
    } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  });

  $("#channel-form").addEventListener("submit", async (event) => {
    event.preventDefault();
    const form = event.target;
    try {
      await api("/api/market/admin/relay/channels", {
        method: "POST",
        body: {
          label: form.label.value.trim(),
          region: form.region.value.trim() || "cn",
          upstream_ref: form.upstream_ref.value.trim(),
          credential_ref: form.credential_ref.value.trim(),
          enabled: true,
        },
      });
      form.reset();
      toast("渠道已登记");
      await loadOps();
    } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
  });

  // ------------------------------------------------------------------ boot
  $("#connect").addEventListener("click", async () => {
    const token = $("#admin-token").value.trim();
    if (!token) { toast("请填写管理令牌（ADMIN_TOKEN）", true); $("#admin-token").focus(); return; }
    state.token = token;
    sessionStorage.setItem("mktAdminToken", token);
    const active = $(".view.active")?.id?.replace("view-", "") || "queue";
    await openTab(active);
    const stateNode = $("#state-" + active);
    if (stateNode?.querySelector(".au-state")) {
      const info = stateNode.querySelector(".au-state h3")?.textContent?.trim();
      toast(info || "连接失败，请查看页面内提示", true);
      return;
    }
    toast("已连接");
  });

  ["#refresh-queue", "#refresh-products", "#refresh-appeals", "#refresh-orders", "#refresh-ops"].forEach((selector) => {
    const node = $(selector);
    if (!node) return;
    node.addEventListener("click", () => {
      const tab = selector.replace("#refresh-", "");
      openTab(tab);
    });
  });
  $("#export-csv").addEventListener("click", exportCsv);
  $("#product-status-filter").addEventListener("change", () => openTab("products"));

  if (state.token) $("#admin-token").value = state.token;
  openTab("queue");
})();
