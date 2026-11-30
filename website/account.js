/* Marguerite 官网 · 买家自助页（W2）
 *
 * 三块数据只读同源账户接口：
 *   GET /api/v1/account/orders   → { items: [...] }
 *   GET /api/v1/account/licenses → { items: [...] }
 *   GET /api/v1/account/devices  → { items: [...] }
 * 金额按 amount_minor / payable_minor 除以 100 后用 currency 现场格式化，不写价格字面量。
 * 未登录（HTTP 401）显示登录引导；接口未部署（404）如实写状态码，不补示例数据。
 */
(function () {
  "use strict";

  var SECTIONS = [
    {
      name: "orders", path: "/api/v1/account/orders", empty: "暂无订单记录。",
      columns: ["订单号", "套餐", "状态", "应付金额", "渠道", "创建时间", "支付时间"],
      row: function (item) {
        return [
          item.order_no || item.id,
          item.plan_code,
          orderStatus(item.status),
          moneyText(item.payable_minor != null ? item.payable_minor : item.amount_minor, item.currency),
          item.provider,
          timeText(item.created_at_ms),
          timeText(item.paid_at_ms)
        ];
      }
    },
    {
      name: "licenses", path: "/api/v1/account/licenses", empty: "暂无许可记录。",
      columns: ["许可 ID / 市场订单号", "档位", "状态", "激活时间", "撤销时间", "来源"],
      items: function (data) {
        return data.licenses.concat(data.market_licenses.map(function (item) {
          return { id: item.order_id, status: item.status, source: "市场许可" };
        }));
      },
      row: function (item) {
        return [
          item.id,
          item.tier_id,
          licenseStatus(item.status),
          anyTime(item.activated_at),
          anyTime(item.revoked_at),
          item.source
        ];
      }
    },
    {
      name: "devices", path: "/api/v1/desktop/devices", empty: "暂无绑定设备。",
      items: function (data) { return data; },
      columns: ["设备", "组织 ID", "状态", "绑定时间", "最近活动"],
      row: function (item) {
        return [
          item.device_name,
          item.org_id,
          deviceStatus(item.revoked_at_ms == null ? "active" : "revoked"),
          timeText(item.created_at_ms),
          timeText(item.last_seen_at_ms)
        ];
      }
    }
  ];

  var ORDER_STATUS = {
    pending: "待支付", paid: "已支付", failed: "失败",
    cancelled: "已取消", refunded: "已退款", expired: "已过期"
  };
  var LICENSE_STATUS = { active: "有效", revoked: "已撤销", expired: "已过期", pending: "待激活" };
  var DEVICE_STATUS = { active: "有效", revoked: "已撤销", expired: "已过期", pending: "待激活" };

  function $(selector) { return document.querySelector(selector); }

  function esc(value) {
    return String(value == null ? "" : value).replace(/[&<>"']/g, function (ch) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[ch];
    });
  }

  function orderStatus(status) { return ORDER_STATUS[status] || (status || "—"); }
  function licenseStatus(status) { return LICENSE_STATUS[status] || (status || "—"); }
  function deviceStatus(status) { return DEVICE_STATUS[status] || (status || "—"); }

  function moneyText(minor, currency) {
    if (minor == null || minor === "") return "—";
    var amount = Number(minor) / 100;
    if (!isFinite(amount)) return "—";
    var code = String(currency || "CNY").toUpperCase();
    try {
      return new Intl.NumberFormat("zh-CN", {
        style: "currency", currency: code, maximumFractionDigits: 2
      }).format(amount);
    } catch (error) {
      return amount.toLocaleString("zh-CN") + " " + code;
    }
  }

  function timeText(ms) {
    if (ms == null || ms === "") return "—";
    var value = Number(ms);
    if (!isFinite(value) || value <= 0) return "—";
    return new Date(value).toLocaleString("zh-CN");
  }

  /* 许可的 activated_at / revoked_at 未约定毫秒还是 ISO 字符串，两种都按原值如实展示。 */
  function anyTime(value) {
    if (value == null || value === "") return "—";
    if (typeof value === "number") return timeText(value);
    var parsed = Date.parse(String(value));
    if (!isFinite(parsed)) return String(value);
    return new Date(parsed).toLocaleString("zh-CN");
  }

  function fetchJSON(path) {
    return fetch(path, {
      method: "GET",
      credentials: "same-origin",
      cache: "no-store",
      headers: { Accept: "application/json" }
    }).then(function (response) {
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

  function failureText(section, error) {
    if (error && error.status === 401) {
      return "未登录（HTTP 401）：请先登录后再查看" + sectionLabel(section) + "。登录入口在页头，也可以打开账户中心。";
    }
    if (error && error.status === 404) {
      return "接口未部署（HTTP 404）：" + section.path + " 当前不可用，本页不显示示例数据。";
    }
    if (error && error.status) {
      return "读取失败（HTTP " + error.status + (error.code ? " / " + error.code : "") + "）：" +
        (error.message || "原因未说明") + "。本页不显示示例数据。";
    }
    return "读取失败：" + ((error && error.message) || "网络不可用") + "。本页不显示示例数据。";
  }

  function sectionLabel(section) {
    if (section.name === "orders") return "订单";
    if (section.name === "licenses") return "许可";
    return "设备";
  }

  function renderTable(section, items) {
    var head = "<thead><tr>" + section.columns.map(function (title) {
      return '<th scope="col">' + esc(title) + "</th>";
    }).join("") + "</tr></thead>";
    var body = items.map(function (item) {
      var cells = section.row(item || {});
      return "<tr><th scope=\"row\">" + esc(cells[0] == null || cells[0] === "" ? "—" : cells[0]) + "</th>" +
        cells.slice(1).map(function (cell) {
          return "<td>" + esc(cell == null || cell === "" ? "—" : cell) + "</td>";
        }).join("") + "</tr>";
    }).join("");
    return '<table class="usage-table"><caption>' + esc(sectionLabel(section)) +
      '数据来自 ' + esc(section.path) + "</caption>" + head + "<tbody>" + body + "</tbody></table>";
  }

  function loadSection(section) {
    var host = document.querySelector('[data-account-table="' + section.name + '"]');
    var note = document.querySelector('[data-account-state="' + section.name + '"]');
    if (!host || !note) return Promise.resolve();
    note.textContent = "正在读取" + sectionLabel(section) + "…";
    note.setAttribute("data-state", "loading");
    return fetchJSON(section.path).then(function (payload) {
      var items = section.items ? section.items(payload) : payload.items;
      if (!Array.isArray(items)) throw new Error("响应没有记录列表");
      host.innerHTML = items.length ? renderTable(section, items) : "";
      note.textContent = items.length
        ? "共 " + items.length + " 条，数据来自 " + section.path + "。"
        : section.empty;
      note.setAttribute("data-state", items.length ? "ok" : "empty");
    }).catch(function (error) {
      host.innerHTML = "";
      note.textContent = failureText(section, error);
      note.setAttribute("data-state", "error");
    });
  }

  function boot() {
    if (location.protocol === "file:") {
      SECTIONS.forEach(function (section) {
        var note = document.querySelector('[data-account-state="' + section.name + '"]');
        if (!note) return;
        note.textContent = "本地文件预览：没有同源 /api，无法读取" + sectionLabel(section) + "。请通过服务端访问本站。";
        note.setAttribute("data-state", "error");
      });
      return;
    }
    SECTIONS.forEach(function (section) {
      var button = document.createElement('button');
      button.type = 'button';
      button.className = 'btn btn--ghost';
      button.textContent = '刷新' + sectionLabel(section);
      document.getElementById(section.name).appendChild(button);
      function refresh() {
        button.disabled = true;
        loadSection(section).finally(function () { button.disabled = false; });
      }
      button.addEventListener('click', refresh);
      refresh();
    });
  }

  if (document.readyState === "loading") {
    document.addEventListener("DOMContentLoaded", boot, { once: true });
  } else {
    boot();
  }
}());
