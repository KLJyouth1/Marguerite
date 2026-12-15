(function () {
  "use strict";

  var API = "/api/store/catalog";
  var MODEL_LABELS = { "marguerite-m-lite": "Marguerite M Lite" };
  var PAY_STATUS_CHECKS = 100;
  var PAY_PROGRESS_PAUSE_MS = 1200;
  var state = { data: null };

  var $ = function (selector, root) { return (root || document).querySelector(selector); };
  var $$ = function (selector, root) { return Array.prototype.slice.call((root || document).querySelectorAll(selector)); };

  function esc(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
    });
  }

  function money(minor) {
    var value = Number(minor || 0) / 100;
    var fixed = Number.isInteger(value) ? value.toLocaleString("zh-CN") : value.toLocaleString("zh-CN", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
    return "¥" + fixed;
  }

  function tokenText(value) {
    var number = Number(value || 0);
    if (number >= 1e9) {
      var billions = number / 1e9;
      return (billions % 1 ? billions.toFixed(2).replace(/0+$/, "").replace(/\.$/, "") : String(billions)) + "B";
    }
    if (number >= 1e6) return (number / 1e6).toFixed(number % 1e6 ? 1 : 0) + "M";
    if (number >= 1e3) return Math.round(number / 1e3) + "K";
    return String(number);
  }

  function modelLabel(id) {
    return MODEL_LABELS[id] || id;
  }

  function modelText(plan) {
    var ids = plan.model_ids || [];
    if (ids.indexOf("*") >= 0) return "全部已发布模型";
    return ids.length ? ids.map(modelLabel).join("、") : "自带密钥";
  }

  function contextText(value) {
    return Number(value || 0).toLocaleString("zh-CN");
  }

  function perMillion(micros) {
    return money(Number(micros || 0) / 10000);
  }

  function planPrice(plan) {
    var monthly = Number(plan.price && plan.price.monthly_minor || 0);
    if (monthly === 0) {
      var free = plan.code === "free";
      return {
        main: free ? "免费" : "定制",
        suffix: free ? "永久" : "尚未开通",
        sub: free ? "不限期" : "预登记，不产生订单",
      };
    }
    return { main: money(monthly), suffix: "/ 月", sub: "按月订阅" };
  }

  // 能力字典只认接口的 feature_catalog（键 + 中文名 + 分类 + 说明）。
  // 旧顶层 rights 已从响应移除，不再读取；缺失时由 renderMatrix 明确报错。
  function featureCatalog() {
    var catalog = state.data && state.data.feature_catalog;
    return Array.isArray(catalog) && catalog.length ? catalog : null;
  }

  function catalogMap(catalog) {
    var map = {};
    (catalog || []).forEach(function (item) { map[item.key] = item; });
    return map;
  }

  // 恒禁用只认 feature_catalog[].always_disabled，前端不再维护禁用名单。
  // default_enabled 只描述目录默认值，不代表档位是否发放，禁止用于「未启用」判断。
  function isAlwaysDisabled(item) {
    return !!(item && item.always_disabled === true);
  }

  function deniedKeys(plan) {
    return Array.isArray(plan.denied_features) ? plan.denied_features : null;
  }

  var CATEGORY_LABELS = {
    workbench: "工作台能力",
    cloud: "云端通道",
    market: "资产市场",
    organization: "组织与治理",
    governance: "组织与治理",
    support: "支持",
  };
  var CATEGORY_ORDER = ["workbench", "cloud", "market", "organization", "governance", "support"];

  // 方案权益键的唯一来源是接口返回的 plans[].features（来自 license_tiers）。
  function planKeys(plan) {
    var keys = (plan.features && plan.features.length) ? plan.features : plan.rights;
    return Array.isArray(keys) ? keys.filter(function (key) { return typeof key === "string" && key; }) : [];
  }

  function groupCatalog(catalog) {
    var groups = [];
    var index = {};
    catalog.forEach(function (item) {
      var category = item.category || "other";
      if (index[category] == null) {
        index[category] = groups.length;
        groups.push({ id: category, name: CATEGORY_LABELS[category] || "其它（" + category + "）", items: [] });
      }
      groups[index[category]].items.push(item);
    });
    groups.sort(function (a, b) {
      var left = CATEGORY_ORDER.indexOf(a.id);
      var right = CATEGORY_ORDER.indexOf(b.id);
      return (left < 0 ? 99 : left) - (right < 0 ? 99 : right);
    });
    return groups;
  }

  function renderRack() {
    var models = (state.data.models || []).slice().sort(function (a, b) {
      return Number(a.sort_order || 100) - Number(b.sort_order || 100);
    }).slice(0, 4);
    var host = $("[data-rack]");
    if (!host) return;
    host.innerHTML = models.map(function (model, index) {
      var width = Math.min(100, Math.max(22, 100 - index * 16));
      var live = model.available !== false;
      return '<div class="rack__row">' +
        '<div><div class="rack__name">' + esc(model.display_name) + ' <small>' + esc(model.id) + " · " + esc(model.version) + "</small></div>" +
        '<div class="rack__bar"><i style="width:' + width + '%"></i></div></div>' +
        '<span class="rack__ver">' + (live ? "LIVE" : "SOON") + "</span></div>";
    }).join("");
    var versions = models.map(function (model) { return model.version; }).filter(Boolean);
    $("[data-rack-version]").textContent = versions.length ? "v " + versions[0] : "v —";
    $("[data-stat-models]").textContent = String((state.data.models || []).length);
    var maxContext = Math.max.apply(null, (state.data.models || []).map(function (model) { return Number(model.context_window || 0); }).concat([0]));
    $("[data-stat-context]").textContent = maxContext ? contextText(maxContext) : "—";
    var catalog = featureCatalog();
    $("[data-stat-rights]").textContent = catalog ? String(catalog.length) : "—";
    var region = state.data.vendor && state.data.vendor.region;
    if (region) $$("[data-region]").forEach(function (node) { node.textContent = region; });
  }

  function renderPlans() {
    var host = $("[data-plans]");
    var map = catalogMap(featureCatalog());
    var paymentMethods = (state.data && state.data.payments && state.data.payments.methods) || [];
    var paymentReady = paymentMethods.length > 0;
    host.innerHTML = (state.data.plans || []).filter(function (plan) { return plan.active !== false; }).map(function (plan) {
      var price = planPrice(plan);
      var rights = planKeys(plan);
      var active = rights.filter(function (key) { return !isAlwaysDisabled(map[key]); });
      var disabled = rights.filter(function (key) { return isAlwaysDisabled(map[key]); });
      var keyRights = active.slice(0, 3).map(function (key) {
        var item = map[key];
        return '<span class="right-pill"' + (item ? "" : ' title="feature_catalog 未提供该键的名称"') + ">" + esc(item ? item.name : key) + "</span>";
      }).join("");
      if (active.length > 3) {
        keyRights += '<a class="plan__more" href="#rights">+' + (active.length - 3) + " 项 · 完整权益</a>";
      }
      keyRights += disabled.map(function (key) {
        var item = map[key];
        return '<span class="right-pill right-pill--off">' + esc(item ? item.name : key) + "</span>";
      }).join("");
      var models = modelText(plan);
      var organization = plan.tier_id === "small_organization" || plan.tier_id === "enterprise";
      var priceClass = /^[\u00a5\d]/.test(price.main) ? "" : " plan__price--text";
      var quota = plan.token_quota ? tokenText(plan.token_quota) : "自带密钥";
      var rpm = plan.rpm ? plan.rpm.toLocaleString("zh-CN") : "—";
      var concurrency = plan.concurrency || "—";
      var seats = organization ? "暂未提供成员服务（候补）" : (plan.seats || 1);
      var keys = plan.key_limit < 0 ? "不限" : (plan.key_limit || "—");
    return '<article class="plan' + (plan.highlight ? " plan--hot" : "") + '">' +
        (plan.badge ? '<span class="plan__badge">' + esc(plan.badge) + "</span>" : "") +
        '<div><div class="plan__name">' + esc(plan.name) + '</div><p class="plan__tagline">' + esc(plan.tagline || "") + "</p></div>" +
        '<div class="plan__price' + priceClass + '"><b>' + esc(price.main) + "</b><span>" + esc(price.suffix) + "</span></div>" +
        '<p class="plan__billing">' + esc(price.sub) + "</p>" +
        '<dl class="plan__metrics" aria-label="核心规格">' +
        '<div class="' + (plan.token_quota ? "plan__metric" : "plan__metric plan__metric--text") + '"><dt>月额度</dt><dd>' + esc(quota) + "</dd></div>" +
        "<div><dt>RPM</dt><dd>" + esc(rpm) + "</dd></div>" +
        "<div><dt>并发</dt><dd>" + esc(concurrency) + "</dd></div>" +
        "</dl>" +
        '<div class="plan__rights">' + keyRights + "</div>" +
        '<details class="plan__details"><summary>成员、密钥与模型</summary>' +
        '<dl class="plan__specs">' +
        "<div><dt>成员上限</dt><dd>" + esc(seats) + "</dd></div>" +
        "<div><dt>密钥</dt><dd>" + esc(keys) + "</dd></div>" +
        "<div><dt>模型</dt><dd>" + esc(models) + "</dd></div>" +
        "</dl></details>" +
        '<div class="plan__cta">' + (
          plan.code === "free"
            ? '<a class="btn btn--line" href="download.html">下载本地版</a>'
            : plan.purchase_enabled === true
              ? '<button type="button" class="btn ' + (plan.highlight ? "btn--solid" : "btn--line") + '" data-buy="' + esc(plan.plan_code || plan.code) + '">' +
                "选择支付方式 · " + esc(price.main) + '</button>'
              : '<a class="btn btn--line" href="license.html#license">' +
                (organization ? "登记团队候补 / 合同咨询" : "预登记") + '</a>'
        ) + "</div>" +
        "</article>";
    }).join("");
  }

  function renderMatrix() {
    var table = $("[data-matrix]");
    if (!table) return;
    var plans = (state.data.plans || []).filter(function (plan) { return plan.active !== false; });
    var catalog = featureCatalog();
    var hotIndex = plans.findIndex(function (plan) { return plan.highlight; });
    var head = "<tr><th scope=\"col\">能力</th>" + plans.map(function (plan, index) {
      return '<th scope="col" class="' + (index === hotIndex ? "col-hot" : "") + '">' + esc(plan.name) +
        "<small>" + esc(planPrice(plan).main) + " · " + esc(plan.token_quota ? tokenText(plan.token_quota) + " tok" : "本地") + "</small></th>";
    }).join("") + "</tr>";
    table.tHead.innerHTML = head;
    if (!catalog) {
      var rightsPanel = table.closest ? table.closest(".rights-detail") : null;
      if (rightsPanel) rightsPanel.open = true;
      table.tBodies[0].innerHTML = '<tr><td class="matrix-error" colspan="' + (plans.length + 1) +
        '">接口未返回 feature_catalog，权益矩阵无法渲染。请检查 /api/store/catalog 或后端版本；这里不会用空表冒充“无权益”。</td></tr>';
      return;
    }
    var map = catalogMap(catalog);

    var specRows = [
      ["月度 token 额度", function (plan) { return plan.token_quota ? tokenText(plan.token_quota) : "—"; }],
      ["RPM 上限", function (plan) { return plan.rpm ? plan.rpm.toLocaleString("zh-CN") : "—"; }],
      ["并发", function (plan) { return plan.concurrency ? String(plan.concurrency) : "—"; }],
      ["成员上限", function (plan) {
        var organization = plan.tier_id === "small_organization" || plan.tier_id === "enterprise";
        return organization ? "暂未提供成员服务（候补）" : String(plan.seats || 1);
      }],
      ["密钥上限", function (plan) { return plan.key_limit < 0 ? "不限" : String(plan.key_limit || "—"); }],
      ["可用模型", function (plan) { return modelText(plan); }],
    ];
    var body = '<tr class="group"><th scope="row" colspan="' + (plans.length + 1) + '">规格</th></tr>';
    body += specRows.map(function (row) {
      return "<tr><th scope=\"row\">" + esc(row[0]) + "</th>" + plans.map(function (plan, index) {
        return '<td class="' + (index === hotIndex ? "col-hot" : "") + '" style="font-family:var(--mono);color:var(--text)">' + esc(row[1](plan)) + "</td>";
      }).join("") + "</tr>";
    }).join("");

    var groups = groupCatalog(catalog);
    groups.forEach(function (group) {
      body += '<tr class="group"><th scope="row" colspan="' + (plans.length + 1) + '">' + esc(group.name) + "</th></tr>";
      group.items.forEach(function (item) {
        var desc = item.description || "";
        var disabled = isAlwaysDisabled(item);
        body += "<tr><th scope=\"row\" title=\"" + esc(desc) + "\">" + esc(item.name) +
          (desc ? "<small>" + esc(desc) + "</small>" : "") + "</th>" +
          plans.map(function (plan, index) {
            var hot = index === hotIndex ? " col-hot" : "";
            if (disabled) return '<td class="off' + hot + '">未启用</td>';
            var has = planKeys(plan).indexOf(item.key) >= 0;
            if (has) return '<td class="yes' + hot + '">●</td>';
            var denied = deniedKeys(plan);
            if (denied && denied.indexOf(item.key) >= 0) return '<td class="denied' + hot + '">不含</td>';
            return '<td class="no' + hot + '">—</td>';
          }).join("") + "</tr>";
      });
    });

    // denied_features 缺失时，「—」无法区分「不含」与「未提供」。必须显式告知，
    // 不能静默当成「没有拒绝项」。
    var missingDenied = plans.filter(function (plan) { return !Array.isArray(plan.denied_features); });
    if (missingDenied.length) {
      body += '<tr><td class="matrix-warn" colspan="' + (plans.length + 1) + '">接口未返回 plans[].denied_features（' +
        esc(missingDenied.map(function (plan) { return plan.name; }).join("、")) +
        '）：这些档的「—」无法区分「不含」与「未提供」，已按未知处理。</td></tr>';
    }

    // 旧键归宿只认 legacy_rights_map：mapped 标「已并入 X」，retired 显示服务端给的原因，
    // 这一整段一律不勾选。
    var legacy = Array.isArray(state.data.legacy_rights_map) ? state.data.legacy_rights_map : [];
    if (legacy.length) {
      body += '<tr class="group"><th scope="row" colspan="' + (plans.length + 1) + '">旧版权益键（已退出公开目录）</th></tr>';
      legacy.forEach(function (row) {
        var text;
        if (row.status === "mapped") {
          var target = map[row.replacement_key];
          text = "已并入 " + (target ? target.name : row.replacement_key);
        } else {
          text = row.note || "该权益暂未接入";
        }
        body += '<tr class="legacy"><th scope="row" title="' + esc(row.note || "") + '">' + esc(row.legacy_name) +
          (row.note ? "<small>" + esc(row.note) + "</small>" : "") + "</th>" +
          '<td class="pending" colspan="' + plans.length + '">' + esc(text) + "</td></tr>";
      });
    } else {
      body += '<tr class="legacy"><td class="pending" colspan="' + (plans.length + 1) +
        '">接口未返回 legacy_rights_map，旧版权益无法对账</td></tr>';
    }
    table.tBodies[0].innerHTML = body;
  }

  function renderModels() {
    var host = $("[data-models]");
    var models = (state.data.models || []).slice().sort(function (a, b) {
      return Number(a.sort_order || 100) - Number(b.sort_order || 100);
    });
    host.innerHTML = models.map(function (model) {
      var stage = model.release_stage || "未声明";
      var live = model.available !== false;
      var capabilities = (model.capabilities || []).map(function (cap) {
        return '<span class="tag">' + esc(cap) + "</span>";
      }).join("");
      return '<article class="model">' +
        '<div class="model__top"><div><div class="model__name">' + esc(model.display_name) + "</div>" +
        '<div class="model__id">' + esc(model.id) + " · " + esc(model.version) + "</div></div>" +
        '<span class="model__family">' + esc(model.family || "M") + "</span></div>" +
        "<p>" + esc(model.summary || "") + "</p>" +
        '<div class="model__tags"><span class="tag ' + (live ? "tag--live" : "tag--soon") + '">' + (live ? "已开放" : "未开放") + "</span>" +
        '<span class="tag">发布阶段 · ' + esc(stage) + "</span>" + capabilities + "</div>" +
        '<dl class="model__specs">' +
        "<div><dt>上下文</dt><dd>" + contextText(model.context_window) + "</dd></div>" +
        "<div><dt>最大输出</dt><dd>" + contextText(model.max_output) + "</dd></div>" +
        "<div><dt>缓存</dt><dd>" + perMillion(model.pricing && model.pricing.cached_input_micros_per_mtok) + "</dd></div>" +
        "</dl>" +
        '<div class="model__price"><span>输入 <b>' + perMillion(model.pricing && model.pricing.input_micros_per_mtok) + "</b>/M</span>" +
        "<span>输出 <b>" + perMillion(model.pricing && model.pricing.output_micros_per_mtok) + "</b>/M</span></div>" +
        "</article>";
    }).join("");
  }

  function renderPacks() {
    var host = $("[data-packs]");
    host.innerHTML = (state.data.packs || []).filter(function (pack) { return pack.active !== false; }).map(function (pack) {
      var total = Number(pack.total_tokens || (Number(pack.tokens || 0) + Number(pack.bonus_tokens || 0)));
      var unit = Number(pack.unit_price_micros_per_mtok || 0);
      return '<article class="pack">' +
        "<div><div class=\"pack__name\">" + esc(pack.name) +
        (pack.badge ? ' <span class="pack__badge">' + esc(pack.badge) + "</span>" : "") +
        "<small>" + esc(pack.subtitle || "") + "</small></div>" +
        "</div>" +
        '<div class="pack__cell">' + tokenText(total) + "<small>tokens · 总额度</small></div>" +
        '<div class="pack__cell pack__cell--unit">' + (unit ? money(unit / 10000) : "—") + "<small>每百万 token</small></div>" +
        '<div class="pack__cell pack__cell--validity">' + (pack.validity_days ? esc(pack.validity_days) + " 天" : "未声明") + "<small>有效期</small></div>" +
        '<div class="pack__price">' + money(pack.price_minor) + "</div>" +
        '<div class="pack__buy"><a class="btn btn--line" href="license.html#license">预约开通</a></div>' +
        '<details class="pack__details"><summary>权益说明</summary>' +
        '<ul class="pack__perks">' + (pack.perks || []).map(function (perk) { return "<li>" + esc(perk) + "</li>"; }).join("") + "</ul></details>" +
        "</article>";
    }).join("");
  }

  function renderSource(source) {
    var node = $("[data-source]");
    if (!node) return;
    node.hidden = false;
    if (source === "live") {
      node.textContent = "数据来源：后台实时目录（/api/store/catalog）。";
    } else {
      node.textContent = "未读取到后台目录：本页保持空态，不回退到示例或静态副本。";
    }
  }

  function render() {
    renderRack();
    renderPlans();
    renderMatrix();
    renderModels();
    renderPacks();
  }

  // ---------------------------------------------------------------------
  // 结账：查会话 → 建单 → 渠道付 → 轮询到账
  // ---------------------------------------------------------------------
  function requestJSON(path, options) {
    options = options || {};
    options.credentials = "same-origin";
    options.headers = Object.assign({ Accept: "application/json" }, options.headers || {});
    if (options.body) options.headers["Content-Type"] = "application/json";
    return fetch(path, options).then(function (response) {
      return response.text().then(function (text) {
        var data = {};
        try { data = text ? JSON.parse(text) : {}; } catch (e) {}
        if (!response.ok) {
          var error = new Error(data.error || data.detail || ("HTTP " + response.status));
          error.status = response.status;
          error.code = data.code || "";
          throw error;
        }
        return data;
      });
    });
  }

  function payModal(order, payment, orgId) {
    var wrap = document.createElement("div");
    wrap.setAttribute("role", "dialog");
    wrap.setAttribute("aria-modal", "true");
    wrap.style.cssText = "position:fixed;inset:0;z-index:9999;display:flex;align-items:center;justify-content:center;background:rgba(6,8,14,.72);padding:24px";
    var qr = payment && payment.code_url
      ? '<img alt="微信支付二维码" width="220" height="220" style="display:block;margin:14px auto;background:#fff;padding:10px;border-radius:12px" src="/api/v1/payments/qr?data=' + encodeURIComponent(payment.code_url) + '">'
      : '<p style="color:#c9cdd6;font-size:13px">当前渠道无需扫码，请在账户中心完成支付。</p>';
    wrap.innerHTML =
      '<div style="max-width:380px;width:100%;background:#14161d;color:#f4f5f7;border:1px solid #2a2e39;border-radius:16px;padding:22px;font:14px/1.6 system-ui,sans-serif">' +
        '<div style="display:flex;justify-content:space-between;align-items:center">' +
          '<strong style="font-size:16px">' + (payment && payment.provider === 'wechat' ? '微信扫码支付' : '支付确认') + '</strong>' +
          '<button type="button" data-close aria-label="关闭" style="background:none;border:0;color:#9aa0ad;font-size:22px;cursor:pointer">×</button>' +
        '</div>' +
        '<p style="color:#9aa0ad;margin:6px 0 0">订单 ' + esc(order.id) + ' · 应付 ' + money(order.payable_minor) + '</p>' +
        qr +
        '<p data-status style="color:#9aa0ad;margin:10px 0 0">等待支付，页面会自动刷新状态…</p>' +
        (payment && payment.code_url
          ? '<p style="margin:8px 0 0"><a style="color:#8ab4ff;word-break:break-all" href="' + esc(payment.code_url) + '" rel="noopener">在微信中打开支付链接</a></p>'
          : '') +
      '</div>';
    document.body.appendChild(wrap);
    wrap.addEventListener("click", function (event) {
      if (event.target === wrap || event.target.hasAttribute("data-close")) wrap.remove();
    });
    var status = wrap.querySelector("[data-status]");
    var tries = 0;
    var timer = setInterval(function () {
      tries += 1;
      if (tries > PAY_STATUS_CHECKS) {
        clearInterval(timer);
        if (status) status.textContent = "支付状态未确认，请到账户中心查看订单。";
        return;
      }
      requestJSON("/api/v1/orgs/" + encodeURIComponent(orgId) + "/orders/" + encodeURIComponent(order.id))
        .then(function (fresh) {
          if (fresh.status === "paid") {
            clearInterval(timer);
            if (status) status.textContent = "支付成功，权益已到账。桌面端会在 15 秒内自动同步，无需重启。";
            setTimeout(function () { wrap.remove(); load(); }, PAY_PROGRESS_PAUSE_MS);
          } else if (fresh.status === "failed" || fresh.status === "cancelled") {
            clearInterval(timer);
            if (status) status.textContent = "订单已" + (fresh.status === "failed" ? "失败" : "取消") + "，请重新下单。";
          }
        })
        .catch(function () {});
    }, 3000);
  }

  function couponCodes() {
    var input = $("#coupon-code");
    if (!input || !input.value) return [];
    return input.value.split(/[\s,，]+/).filter(function (item) { return !!item; }).slice(0, 3);
  }

  function planByCode(code) {
    var plans = (state.data && state.data.plans) || [];
    for (var i = 0; i < plans.length; i += 1) {
      if ((plans[i].plan_code || plans[i].code) === code) return plans[i];
    }
    return null;
  }

  function paymentChoice(planCode) {
    var methods = (state.data && state.data.payments && state.data.payments.methods) || [];
    var provider = methods.indexOf("wechat") >= 0 ? "wechat" : (methods.indexOf("sandbox") >= 0 ? "sandbox" : "");
    var plan = planByCode(planCode);
    var monthly = Number(plan && plan.price && plan.price.monthly_minor || 0);
    var wrap = document.createElement("div");
    wrap.setAttribute("role", "dialog");
    wrap.setAttribute("aria-modal", "true");
    wrap.style.cssText = "position:fixed;inset:0;z-index:9999;display:flex;align-items:center;justify-content:center;background:rgba(6,8,14,.72);padding:24px";
    wrap.innerHTML =
      '<div style="max-width:440px;width:100%;background:#14161d;color:#f4f5f7;border:1px solid #2a2e39;border-radius:16px;padding:24px;font:14px/1.65 system-ui,sans-serif">' +
        '<div style="display:flex;justify-content:space-between;align-items:center"><strong style="font-size:17px">选择支付方式</strong>'+
        '<button type="button" data-close aria-label="关闭" style="background:none;border:0;color:#9aa0ad;font-size:22px;cursor:pointer">×</button></div>'+
        '<p style="color:#9aa0ad;margin:8px 0 16px">权益在支付成功后自动进入组织账本，不需要另外提交申请。</p>'+
        '<button type="button" data-mode="receipt" style="width:100%;text-align:left;margin:0 0 10px;padding:14px 16px;border:1px solid #3d6b52;border-radius:12px;background:#121e18;color:inherit;cursor:pointer">'+
          '<b style="display:block;font-size:14px">微信扫码 · 收款小票核验' + (monthly ? '（' + money(monthly) + '）' : '') + '</b>'+
          '<span style="color:#9aa0ad;font-size:12.5px">扫码付款后上传「小票单详情」截图，系统读字段、核金额与备注码，运营在风控台放行后开通权益。按原价收款，优惠码不适用。现在就能用。</span></button>'+
        '<button type="button" data-mode="balance" style="width:100%;text-align:left;margin:0 0 10px;padding:14px 16px;border:1px solid #2a2e39;border-radius:12px;background:#1b1e26;color:inherit;cursor:pointer">'+
          '<b style="display:block;font-size:14px">余额支付</b><span style="color:#9aa0ad;font-size:12.5px">仅用账户余额结算；余额不足会提示改用第三方支付，不会生成待支付死单。</span></button>'+
        '<button type="button" data-mode="external" '+(provider?'':'disabled ')+'style="width:100%;text-align:left;padding:14px 16px;border:1px solid #2a2e39;border-radius:12px;background:#1b1e26;color:inherit;cursor:'+(provider?'pointer':'not-allowed')+';opacity:'+(provider?'1':'.55')+'">'+
          '<b style="display:block;font-size:14px">全额第三方支付</b><span style="color:#9aa0ad;font-size:12.5px">'+(provider?'不扣余额，直接创建第三方待支付订单。':'商户号还没批下来，这条通道不会创建订单。需要现在付款请用上面的「微信扫码 · 收款小票核验」。')+'</span></button>'+
      '</div>';
    document.body.appendChild(wrap);
    wrap.addEventListener("click", function (event) {
      if (event.target === wrap || event.target.hasAttribute("data-close")) { wrap.remove(); return; }
      var target = event.target.closest ? event.target.closest("[data-mode]") : null;
      if (!target || target.disabled) return;
      wrap.remove();
      checkout(planCode, target.getAttribute("data-mode"));
    });
  }

  // 收款小票核验通道：建单前先解析组织（权益必须归属某个组织），
  // 付款弹窗走 /receipt/pay-widget.js —— 与账户中心共用同一份实现。
  function receiptCheckout(planCode) {
    var plan = planByCode(planCode);
    var monthly = Number(plan && plan.price && plan.price.monthly_minor || 0);
    if (!monthly) { alert("该档位没有可支付的价格，不创建订单。"); return; }
    if (!window.ReceiptPay) { alert("付款组件未加载，请刷新页面重试。"); return; }
    requestJSON("/api/v1/auth/session").then(function (session) {
      if (!session || session.authenticated !== true) {
        location.href = "/account/?mode=login&next=" + encodeURIComponent("/pro.html#plans");
        return null;
      }
      var org = (session.memberships || [])[0] || {};
      var orgId = org.org_id || org.id || "";
      if (!orgId) throw new Error("当前账户没有可下单的组织");
      return window.ReceiptPay.open({
        amountCents: monthly,
        label: (plan && plan.name ? plan.name : planCode) + " 套餐",
        note: "marguerite " + planCode + " " + orgId,
        onApproved: function () { load(); },
      });
    }).catch(function (error) {
      alert("收款核验通道建单失败：" + (error && error.message ? error.message : "未知错误"));
    });
  }

  function checkout(planCode, mode) {
    if (mode === "receipt") { receiptCheckout(planCode); return; }
    var methods = (state.data && state.data.payments && state.data.payments.methods) || [];
    var provider = methods.indexOf("wechat") >= 0 ? "wechat" : (methods.indexOf("sandbox") >= 0 ? "sandbox" : "");
    var externalOnly = mode === "external";
    if (externalOnly && !provider) {
      alert("第三方支付通道尚未配置：现在不会创建订单，也不会显示虚假的支付成功。部署侧配置微信支付或沙箱支付后再试。");
      return;
    }
    if (!externalOnly) provider = "balance";
    requestJSON("/api/v1/auth/session").then(function (session) {
      if (!session || session.authenticated !== true) {
        location.href = "/account/?mode=login&next=" + encodeURIComponent("/pro.html#plans");
        return null;
      }
      var org = (session.memberships || [])[0] || {};
      var orgId = org.org_id || org.id;
      if (!orgId) throw new Error("当前账户没有可下单的组织");
      return requestJSON("/api/v1/auth/refresh", { method: "POST" }).then(function (auth) {
        var headers = { "X-CSRF-Token": auth.csrf_token || "" };
        var idempotency = "web-" + planCode + "-" + Date.now();
        return requestJSON("/api/v1/orgs/" + encodeURIComponent(orgId) + "/orders", {
          method: "POST",
          headers: Object.assign({ "Idempotency-Key": idempotency }, headers),
          body: JSON.stringify({
            plan_code: planCode, provider: provider, use_balance: !externalOnly,
            coupon_codes: couponCodes(),
          }),
        }).then(function (order) {
          if (order.status === "paid") return { order: order, payment: null, orgId: orgId };
          return requestJSON("/api/v1/orgs/" + encodeURIComponent(orgId) + "/orders/" + encodeURIComponent(order.id) + "/pay", {
            method: "POST", headers: headers,
          }).then(function (data) {
            return { order: data.order || order, payment: data.payment || null, orgId: orgId };
          }).catch(function (error) {
            // 订单已经真实创建但支付通道不可用：保留订单号，展示 pending 状态，不能假装成功。
            if (error && error.code === "PAYMENT_NOT_CONFIGURED") {
              return { order: order, payment: null, orgId: orgId, pending: true, reason: error.message };
            }
            throw error;
          });
        });
      });
    }).then(function (result) {
      if (!result) return;
      if (result.order && result.order.status === "paid") {
        alert("订单已支付成功，权益已进入账户；桌面端会在 15 秒内自动同步。");
        load();
        return;
      }
      if (result.pending) {
        alert("订单已创建（" + result.order.id + "），但支付通道未配置，当前为待支付状态。请在支付配置完成后到账户中心继续支付。" + (result.reason ? "\n" + result.reason : ""));
        return;
      }
      payModal(result.order, result.payment, result.orgId);
    }).catch(function (error) {
      if (error && error.code === "PAYMENT_NOT_CONFIGURED") {
        alert("支付通道尚未配置，订单未创建。部署侧配置支付后再试。");
        return;
      }
      if (error && error.code === "BALANCE_INSUFFICIENT") {
        alert("账户余额不足，未创建订单。请先充值余额，或选择第三方支付（当前通道未配置时不可用）。");
        return;
      }
      alert("下单失败：" + (error && error.message ? error.message : "未知错误"));
    });
  }

  function bind() {
    document.addEventListener("click", function (event) {
      var trigger = event.target.closest ? event.target.closest("[data-buy]") : null;
      if (!trigger) return;
      event.preventDefault();
      paymentChoice(trigger.getAttribute("data-buy"));
    });
  }

  function getJSON(url) {
    return fetch(url, { headers: { Accept: "application/json" }, credentials: "same-origin" })
      .then(function (response) {
        if (!response.ok) throw new Error("HTTP " + response.status);
        return response.json();
      });
  }

  function load() {
    getJSON(API)
      .then(function (data) {
        if (!data || !Array.isArray(data.models)) throw new Error("empty");
        state.data = data;
        render();
        renderSource("live");
      })
      .catch(function () {
        state.data = { vendor: {}, models: [], plans: [], packs: [], feature_catalog: null, legacy_rights_map: [] };
        render();
        renderSource("none");
        var rightsPanel = $(".rights-detail");
        if (rightsPanel) rightsPanel.open = true;
      });
  }

  document.documentElement.classList.add("js");
  bind();
  load();
}());
