/* Marguerite 官网服务档位页 · 自助购买区（W1）
 *
 * 价格、币种与可购买性只来自同源 /api/license-tiers 与 /api/plans，页面与脚本里不写价格字面量。
 * 下单链路与 pro.js 保持一致：
 *   GET /api/v1/auth/session → POST /api/v1/auth/refresh（取 csrf_token）
 *   → POST /api/v1/orgs/{org_id}/orders（带 Idempotency-Key 与 X-CSRF-Token）
 *   → POST /api/v1/orgs/{org_id}/orders/{order_id}/pay
 * 任何失败都写进状态行并标 data-state="error"，不把失败或待支付渲染成成功。
 */
(function () {
  "use strict";

  var TIERS_API = "/api/license-tiers";
  var PLANS_API = "/api/plans";
  var SESSION_API = "/api/v1/auth/session";

  var state = {
    tiers: [],
    plans: [],
    session: null,
    sessionKnown: false,
    busy: false,
    orderId: "",
    orgId: ""
  };

  function $(selector) { return document.querySelector(selector); }

  function esc(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
    });
  }

  function requestJSON(path, options) {
    options = options || {};
    options.credentials = "same-origin";
    options.headers = Object.assign({ Accept: "application/json" }, options.headers || {});
    if (options.body) options.headers["Content-Type"] = "application/json";
    return fetch(path, options).then(function (response) {
      return response.text().then(function (text) {
        var data = {};
        try { data = text ? JSON.parse(text) : {}; } catch (error) {}
        if (!response.ok) {
          var failure = new Error(data.error || data.detail || ("HTTP " + response.status));
          failure.status = response.status;
          failure.code = data.code || "";
          throw failure;
        }
        return data;
      });
    });
  }

  function money(amount, currency) {
    if (amount == null || amount === "") return "价格待定";
    var value = Number(amount);
    if (!isFinite(value)) return "价格待定";
    var code = String(currency || "CNY").toUpperCase();
    try {
      return new Intl.NumberFormat("zh-CN", {
        style: "currency", currency: code, maximumFractionDigits: 2
      }).format(value);
    } catch (error) {
      return value.toLocaleString("zh-CN") + " " + code;
    }
  }

  function planByCode(code) {
    var plans = state.plans || [];
    for (var index = 0; index < plans.length; index += 1) {
      if (plans[index] && plans[index].plan_code === code) return plans[index];
      if (plans[index] && plans[index].code === code) return plans[index];
    }
    return null;
  }

  function statusNode() { return $("[data-license-buy-status]"); }

  function setStatus(text, stateName) {
    var node = statusNode();
    if (!node) return;
    node.textContent = text;
    node.setAttribute("data-state", stateName || "");
  }

  function setPayStatus(text, stateName) {
    var node = $("[data-license-pay-status]");
    if (!node) return;
    node.textContent = text;
    node.setAttribute("data-state", stateName || "");
  }

  /* 未登录跳转沿用站内既有账户入口 /account/：带 mode=login 与 return 参数（同时给
     next，账户页按 site-auth / pro.js 的既有约定用 next 回跳）。只放本站相对路径，不写域名。 */
  function loginURL() {
    var here = location.pathname + location.search + location.hash;
    return "/account/?mode=login&next=" + encodeURIComponent(here) + "&return=" + encodeURIComponent(here);
  }

  /* 可自助购买：优先认接口的 purchase_enabled；字段缺失时按「个人档 + 价格非空且大于零」判定。
     团队 / 企业档（scope != individual）或价格为空一律不出自助下单按钮。 */
  function eligible(tier) {
    if (tier.purchase_enabled === true) return true;
    if (tier.purchase_enabled === false) return false;
    return tier.scope === "individual" && tier.price != null && Number(tier.price) > 0;
  }

  function priceText(tier) {
    if (tier.price != null) return money(tier.price, tier.currency);
    var plan = planByCode(tier.plan_code);
    var monthly = plan && plan.price && plan.price.monthly_minor;
    if (monthly != null) return money(Number(monthly) / 100, (plan.price && plan.price.currency) || tier.currency);
    return "价格待定";
  }

  function scopeText(scope) {
    if (scope === "individual") return "个人档";
    if (scope === "organization") return "组织档";
    return "范围未标注";
  }

  function quotaText(tier) {
    if (tier.token_quota == null) return "额度未说明";
    if (Number(tier.token_quota) > 0) return Number(tier.token_quota).toLocaleString("zh-CN") + " tokens 每月";
    return "自带密钥";
  }

  function card(tier) {
    var buy = eligible(tier);
    var logged = state.sessionKnown && state.session && state.session.authenticated === true;
    var cta;
    if (!buy) {
      cta = '<a class="btn btn--ghost" href="#licenseApply">登记候补 / 合同咨询</a>';
    } else if (logged) {
      cta = '<button type="button" class="btn btn--solid" data-license-buy-plan="' + esc(tier.plan_code || "") + '">立即购买</button>';
    } else {
      cta = '<a class="btn btn--solid" href="' + esc(loginURL()) + '">登录后购买</a>';
    }
    var note = buy
      ? "可自助下单：微信扫码支付，支付成功后才发放权益。"
      : "该档不开放自助下单，只能登记候补或与运营签合同。";
    return '<article class="license-buy__card" data-tier="' + esc(tier.id) + '">' +
      '<h3>' + esc(tier.name || "未命名档位") + '</h3>' +
      '<p class="license-buy__meta">' + esc(scopeText(tier.scope)) + ' · ' + esc(quotaText(tier)) + '</p>' +
      '<div class="license-buy__price">' + esc(priceText(tier)) + '</div>' +
      (tier.note ? '<p class="license-buy__meta">' + esc(tier.note) + '</p>' : "") +
      '<p class="license-buy__meta">' + esc(note) + '</p>' +
      '<div>' + cta + '</div>' +
      '</article>';
  }

  function render() {
    var grid = $("[data-license-buy-grid]");
    if (!grid) return;
    if (!state.tiers.length) {
      grid.innerHTML = "";
      return;
    }
    grid.innerHTML = state.tiers.map(card).join("");
  }

  function failureDetail(error) {
    var code = error && error.code ? String(error.code) : "";
    var message = error && error.message ? String(error.message) : "未知错误";
    if (code) return "错误码 " + code + "：" + message;
    if (error && error.status) return "HTTP " + error.status + "：" + message;
    return message;
  }

  function setBusy(busy) {
    state.busy = busy;
    var buttons = document.querySelectorAll("[data-license-buy-plan]");
    Array.prototype.forEach.call(buttons, function (button) { button.disabled = busy; });
  }

  function clearPayment() {
    var host = $("[data-license-buy-pay]");
    if (host) {
      host.hidden = true;
      host.innerHTML = "";
    }
    state.orderId = "";
    state.orgId = "";
  }

  function showPaid(order) {
    clearPayment();
    var amount = order && order.payable_minor != null ? order.payable_minor : (order && order.amount_minor);
    setStatus("订单 " + ((order && order.id) || "") + " 已支付成功（应付 " +
      money(amount == null ? null : Number(amount) / 100, order && order.currency) +
      "）。权益由后台发放，账户中心会在同步后显示。", "ok");
  }

  function showFailure(error) {
    setBusy(false);
    var code = error && error.code ? String(error.code) : "";
    var detail = failureDetail(error);
    if (code === "PAYMENT_NOT_CONFIGURED") {
      setStatus("支付通道未配置（" + detail + "）。本次没有产生成功支付，也没有发放任何权益；部署侧配置微信支付后再试。", "error");
      return;
    }
    if (code === "PLAN_NOT_SELF_SERVE") {
      setStatus("该档位不开放自助下单（" + detail + "）。请改用下方预登记或联系运营。", "error");
      return;
    }
    if (code === "BALANCE_INSUFFICIENT") {
      setStatus("账户余额不足（" + detail + "）。未创建订单，也不会显示成功。", "error");
      return;
    }
    setStatus("下单失败（" + detail + "）。没有产生成功支付。", "error");
  }

  function showPayment(order, payment, fresh, orgId) {
    var host = $("[data-license-buy-pay]");
    if (!host) return;
    state.orderId = (fresh && fresh.id) || (order && order.id) || "";
    state.orgId = orgId || "";
    var record = fresh || order || {};
    var minor = record.payable_minor != null ? record.payable_minor : record.amount_minor;
    var amount = money(minor == null ? null : Number(minor) / 100, record.currency);
    var codeUrl = payment && payment.code_url ? String(payment.code_url) : "";
    host.hidden = false;

    if (!codeUrl) {
      host.innerHTML =
        '<p class="license-buy__meta">订单 <b>' + esc(state.orderId) + '</b> 已创建（应付 ' + esc(amount) +
        '），但支付渠道没有返回二维码链接。请到账户中心查看订单状态；本页不会把待支付当成成功。</p>' +
        '<p><button type="button" class="btn btn--ghost" data-license-refresh>刷新订单状态</button></p>' +
        '<p class="license-buy__meta" data-license-pay-status role="status" aria-live="polite">等待支付。</p>';
      setStatus("订单已创建，等待支付；当前渠道没有返回二维码，请到账户中心继续支付。", "pending");
      return;
    }

    host.innerHTML =
      '<p class="license-buy__meta">订单 <b>' + esc(state.orderId) + '</b> · 应付 ' + esc(amount) + '</p>' +
      '<img class="license-buy__qr" alt="微信支付二维码" width="220" height="220" src="/api/v1/payments/qr?data=' +
        encodeURIComponent(codeUrl) + '">' +
      '<p class="license-buy__meta">二维码未显示时，复制下面的支付链接在微信中打开。</p>' +
      '<code class="license-buy__code">' + esc(codeUrl) + '</code>' +
      '<p>' +
        '<button type="button" class="btn btn--ghost" data-license-copy>复制支付链接</button>' +
        '<button type="button" class="btn btn--ghost" data-license-refresh>刷新订单状态</button>' +
      '</p>' +
      '<p class="license-buy__meta" data-license-pay-status role="status" aria-live="polite">订单已创建，扫码支付后点「刷新订单状态」。</p>';
    setStatus("订单已创建，等待微信扫码支付。支付未确认前页面不会显示成功。", "pending");
  }

  function orderStatusText(status) {
    var labels = {
      pending: "待支付", paid: "已支付", failed: "失败", cancelled: "已取消",
      refunded: "已退款", expired: "已过期"
    };
    return labels[status] || (status || "未知状态");
  }

  function refreshOrder() {
    if (!state.orderId || !state.orgId) return;
    setPayStatus("正在刷新订单状态…", "loading");
    requestJSON("/api/v1/orgs/" + encodeURIComponent(state.orgId) + "/orders/" + encodeURIComponent(state.orderId))
      .then(function (order) {
        if (order && order.status === "paid") {
          showPaid(order);
          return;
        }
        if (order && (order.status === "failed" || order.status === "cancelled")) {
          setPayStatus("订单已" + orderStatusText(order.status) + "，请重新下单。", "error");
          setStatus("订单已" + orderStatusText(order.status) + "，没有产生支付成功。", "error");
          return;
        }
        setPayStatus("订单状态：" + orderStatusText(order && order.status) + "。支付完成后再次点刷新。", "");
      })
      .catch(function (error) {
        setPayStatus("刷新失败：" + failureDetail(error), "error");
      });
  }

  function copyCode() {
    var node = $("[data-license-buy-pay] .license-buy__code");
    var text = node ? node.textContent : "";
    if (!text) {
      setPayStatus("没有可复制的支付链接。", "error");
      return;
    }
    var done = function () { setPayStatus("支付链接已复制。", "ok"); };
    var fail = function () { setPayStatus("复制失败：请手动选中上面的链接复制。", "error"); };
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      navigator.clipboard.writeText(text).then(done, fail);
      return;
    }
    var area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    var copied = false;
    try { copied = document.execCommand("copy"); } catch (error) { copied = false; }
    document.body.removeChild(area);
    if (copied) done(); else fail();
  }

  function buy(planCode) {
    if (state.busy) return;
    if (!planCode) {
      setStatus("这个档位没有返回 plan_code，无法下单；请刷新页面或联系运营。", "error");
      return;
    }
    var session = state.session || {};
    /* pro.js 的会话字段是 memberships[].org_id；若后端另给了 orgs 数组也兼容。 */
    var membership = (session.memberships || [])[0] || (session.orgs || [])[0] || {};
    var orgId = membership.org_id || membership.id || "";
    if (!orgId) {
      setStatus("当前账户没有可下单的组织（memberships 为空），未创建订单。请先在账户中心确认组织归属。", "error");
      return;
    }
    setBusy(true);
    setStatus("正在创建订单：先刷新 CSRF，再向组织 " + orgId + " 下单…", "loading");
    requestJSON("/api/v1/auth/refresh", { method: "POST" }).then(function (auth) {
      var headers = { "X-CSRF-Token": (auth && auth.csrf_token) || "" };
      return requestJSON("/api/v1/orgs/" + encodeURIComponent(orgId) + "/orders", {
        method: "POST",
        headers: Object.assign({ "Idempotency-Key": "web-license-" + planCode + "-" + Date.now() }, headers),
        body: JSON.stringify({ plan_code: planCode, provider: "wechat", use_balance: false, coupon_codes: [] })
      }).then(function (order) {
        return { order: order, headers: headers, orgId: orgId };
      });
    }).then(function (ctx) {
      if (!ctx.order || !ctx.order.id) throw new Error("订单接口没有返回订单号");
      if (ctx.order.status === "paid") {
        setBusy(false);
        showPaid(ctx.order);
        return;
      }
      return requestJSON(
        "/api/v1/orgs/" + encodeURIComponent(ctx.orgId) + "/orders/" + encodeURIComponent(ctx.order.id) + "/pay",
        { method: "POST", headers: ctx.headers }
      ).then(function (data) {
        setBusy(false);
        showPayment(ctx.order, data && data.payment, data && data.order, ctx.orgId);
      });
    }).catch(function (error) {
      showFailure(error);
    });
  }

  function bind() {
    document.addEventListener("click", function (event) {
      var target = event.target.closest
        ? event.target.closest("[data-license-buy-plan],[data-license-refresh],[data-license-copy]")
        : null;
      if (!target) return;
      event.preventDefault();
      if (target.hasAttribute("data-license-buy-plan")) {
        buy(target.getAttribute("data-license-buy-plan"));
      } else if (target.hasAttribute("data-license-refresh")) {
        refreshOrder();
      } else {
        copyCode();
      }
    });
  }

  function boot() {
    if (location.protocol === "file:") {
      setStatus("本地文件预览：没有同源 /api，无法读取档位或下单。请通过服务端访问本站。", "error");
      return;
    }
    setStatus("正在读取档位与登录状态…", "loading");
    var tiersRequest = requestJSON(TIERS_API);
    var plansRequest = requestJSON(PLANS_API).catch(function () { return null; });
    var sessionRequest = requestJSON(SESSION_API).catch(function (error) { return { __error: error }; });

    Promise.all([tiersRequest, plansRequest, sessionRequest]).then(function (result) {
      state.tiers = Array.isArray(result[0]) ? result[0] : [];
      state.plans = Array.isArray(result[1]) ? result[1] : [];
      var session = result[2] || {};
      if (session.__error) {
        state.sessionKnown = false;
        state.session = null;
      } else {
        state.sessionKnown = true;
        state.session = session;
      }
      render();
      if (!state.tiers.length) {
        setStatus("后台已连接，但 /api/license-tiers 返回空数组：当前没有可购买档位。本页不补默认档位或示例价格。", "empty");
        return;
      }
      if (!state.sessionKnown) {
        setStatus("会话接口不可用（" + failureDetail(session.__error) +
          "）：现在无法确认登录状态，购买按钮按未登录处理。价格仍来自 /api/license-tiers。", "error");
        return;
      }
      if (state.session && state.session.authenticated === true) {
        setStatus("已登录：选择个人付费档后点「立即购买」，订单与支付状态以接口返回为准。", "");
      } else {
        setStatus("当前未登录：点「登录后购买」会先进入登录，登录成功后回到本页继续下单。", "");
      }
    }).catch(function (error) {
      state.tiers = [];
      render();
      setStatus("档位接口失败：" + failureDetail(error) + " 本页不展示示例档位或示例价格。", "error");
    });
  }

  bind();
  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else {
    boot();
  }
}());
