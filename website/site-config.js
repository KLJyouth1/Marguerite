// GENERATED from campaigns.json + license-tiers.json by scripts/check-pricing-config.py --write-loader; do not edit.
(function (root) {
  'use strict';
  var config = {
  "siteBaseUrl": "",
  "campaigns": [
  {
    "id": "early_bird_202611",
    "title": "商业服务预登记活动（示例）",
    "desc": "商业咨询、技术支持与私有市场空间预登记；软件本体仍按 MIT 提供。",
    "start": "2026-11-03T00:00:00+08:00",
    "end": "2026-12-01T23:59:59+08:00",
    "scope": ["individual", "organization"],
    "visible_pages": ["/index.html", "/license.html", "/market.html"],
    "banner_color": "accent",
    "cta_text": "查看服务档位",
    "cta_href": "/license.html",
    "countdown": true,
    "discount": {"type": "percent", "value": 20},
    "stackable": false,
    "priority": 100,
    "note": "示例值，待所有者确认"
  }
],
  "licenseTiers": [
  {
    "id": "individual-noncommercial",
    "name": "个人非商用",
    "summary": "永久免费，不受任何活动影响。",
    "price": 0,
    "note": "示例值，待所有者确认",
    "included": ["MIT 软件本体", "个人非商用场景", "自由编译与使用"],
    "paid_addons": ["可选商业咨询", "可选授权证明"],
    "limits": ["不包含商业技术支持", "不包含私有市场空间"],
    "mit_disclaimer": "Rust/Python 内核依旧 MIT，任何人可自由编译使用；付费买的是商业咨询、技术支持、私有市场空间、授权证明，不是软件本体。"
  },
  {
    "id": "individual-commercial",
    "name": "个人商用服务",
    "summary": "面向个人商业项目的咨询与支持服务示例。",
    "price": 39,
    "note": "示例值，待所有者确认",
    "included": ["MIT 软件本体", "商业咨询展示位", "授权证明展示位"],
    "paid_addons": ["专项技术支持", "私有市场空间"],
    "limits": ["服务范围与周期待所有者确认", "不构成软件本体出售"],
    "mit_disclaimer": "Rust/Python 内核依旧 MIT，任何人可自由编译使用；付费买的是商业咨询、技术支持、私有市场空间、授权证明，不是软件本体。"
  },
  {
    "id": "small-org",
    "name": "小型组织授权（≤20 人）",
    "summary": "面向不超过 20 名自然人成员的组织，含恰好 20 人。",
    "price": 199,
    "note": "示例值，待所有者确认",
    "member_boundary": {"min": 0, "max": 20, "min_inclusive": true, "max_inclusive": true},
    "member_boundary_note": "成员数按自然人成员数计：≤20 人（含 20）归小型组织；>20 人归企业；不按账号数/席位浮动，也不按并发数。",
    "included": ["MIT 软件本体", "组织商业咨询", "组织授权证明"],
    "paid_addons": ["私有市场空间", "专项技术支持"],
    "limits": ["仅适用于自然人成员数不超过 20 人的组织", "成员同步与核销尚未提供", "未提供组织/成员工作区功能：无组织后台、无成员关系存储"],
    "mit_disclaimer": "Rust/Python 内核依旧 MIT，任何人可自由编译使用；付费买的是商业咨询、技术支持、私有市场空间、授权证明，不是软件本体。"
  },
  {
    "id": "enterprise",
    "name": "企业授权（>20 人）",
    "summary": "面向超过 20 名自然人成员的组织。",
    "price": 999,
    "note": "示例值，待所有者确认",
    "member_boundary": {"min": 20, "max": null, "min_inclusive": false, "max_inclusive": false},
    "member_boundary_note": "成员数按自然人成员数计：≤20 人（含 20）归小型组织；>20 人归企业；不按账号数/席位浮动，也不按并发数。",
    "included": ["MIT 软件本体", "企业商业咨询", "企业授权证明"],
    "paid_addons": ["私有市场空间", "定制技术支持"],
    "limits": ["仅适用于自然人成员数超过 20 人的组织", "合同、发票与服务周期待所有者确认", "未提供组织/成员工作区功能：无组织后台、无成员关系存储"],
    "mit_disclaimer": "Rust/Python 内核依旧 MIT，任何人可自由编译使用；付费买的是商业咨询、技术支持、私有市场空间、授权证明，不是软件本体。"
  }
]
};
  if (typeof module === 'object' && module.exports) module.exports = config;
  else root.MARGUERITE_SITE_CONFIG = config;
}(typeof globalThis !== 'undefined' ? globalThis : this));
