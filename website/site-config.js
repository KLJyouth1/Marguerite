// GENERATED from campaigns.json + license-tiers.json by scripts/check-pricing-config.py --write-loader; do not edit.
(function (root) {
  'use strict';
  var config = {
  "siteBaseUrl": "",
  "campaigns": [
  {
    "id": "early_bird_202611",
    "title": "商业服务预登记活动（示例）",
    "desc": "私有市场空间与授权服务预登记；软件本体仍按 MIT 提供。",
    "start": "2026-11-03T00:00:00+08:00",
    "end": "2026-12-01T23:59:59+08:00",
    "scope": ["individual", "organization"],
    "visible_pages": ["/index.html", "/license.html", "/market.html", "/assets.html"],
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
    "_readme": "只读导出物：全部字段由 scripts/gen-website-tiers.py 从真值（DB / /api/license-tiers）生成；禁止手改，下次生成会覆盖。权益语义只认后台 features / feature_keys。",
    "id": "personal_noncommercial",
    "name": "个人非商用",
    "summary": "个人非商用授权展示；首版定价 0 元，可在后台调整；不含支付或激活",
    "price": 0,
    "currency": "CNY",
    "scope": "individual",
    "note": "档位、价格与权益来自后台配置；以账户中心实际开通状态为准",
    "features": [
      "本地 BYOK",
      "个人工作区",
      "社区更新"
    ],
    "feature_keys": [
      "workbench.chat"
    ],
    "included": [
      "本地 BYOK",
      "个人工作区",
      "社区更新"
    ],
    "paid_addons": [
      "升级后获得私有市场资产读取（market.private.read）",
      "升级后获得私有市场资产下载（market.private.download）",
      "升级后获得workbench.agents.multi（workbench.agents.multi）",
      "升级后获得workbench.export.pdf（workbench.export.pdf）",
      "升级后获得workbench.models.premium（workbench.models.premium）",
      "升级后获得workbench.tools.browser（workbench.tools.browser）",
      "升级后获得workbench.tools.shell（workbench.tools.shell）"
    ],
    "limits": [
      "不含私有市场资产读取（market.private.read）",
      "不含私有市场资产下载（market.private.download）",
      "不含组织可见性资产（organization.workspace；服务尚未启用）"
    ],
    "unavailable_features": [],
    "mit_disclaimer": "Rust/Python 内核依旧 MIT，任何人可自由编译使用；付费只针对云端推理与额度服务，不是软件本体，不改变本地软件授权；可购买性以账户中心实际订单状态为准。",
    "member_boundary": {
      "min": null,
      "max": null,
      "min_inclusive": true,
      "max_inclusive": false
    },
    "token_quota": 0,
    "rpm": 0,
    "max_concurrency": 0,
    "allowed_models": [],
    "asset_visibility": [
      "public"
    ],
    "channel_scope": "none",
    "key_limit": 0
  },
  {
    "_readme": "只读导出物：全部字段由 scripts/gen-website-tiers.py 从真值（DB / /api/license-tiers）生成；禁止手改，下次生成会覆盖。权益语义只认后台 features / feature_keys。",
    "id": "personal_commercial",
    "name": "个人商用",
    "summary": "个人商用授权展示；首版定价 39 元，可在后台调整",
    "price": 39,
    "currency": "CNY",
    "scope": "individual",
    "note": "档位、价格与权益来自后台配置；以账户中心实际开通状态为准",
    "features": [
      "个人商用授权",
      "300 万 token / 月",
      "60 RPM · 单密钥"
    ],
    "feature_keys": [
      "workbench.chat",
      "workbench.tools.shell",
      "workbench.export.pdf",
      "market.private.read",
      "market.private.download"
    ],
    "included": [
      "个人商用授权",
      "300 万 token / 月",
      "60 RPM · 单密钥"
    ],
    "paid_addons": [
      "升级后获得workbench.agents.multi（workbench.agents.multi）",
      "升级后获得workbench.models.premium（workbench.models.premium）",
      "升级后获得workbench.tools.browser（workbench.tools.browser）"
    ],
    "limits": [
      "不含组织可见性资产（organization.workspace；服务尚未启用）"
    ],
    "unavailable_features": [],
    "mit_disclaimer": "Rust/Python 内核依旧 MIT，任何人可自由编译使用；付费只针对云端推理与额度服务，不是软件本体，不改变本地软件授权；可购买性以账户中心实际订单状态为准。",
    "member_boundary": {
      "min": null,
      "max": null,
      "min_inclusive": true,
      "max_inclusive": false
    },
    "token_quota": 3000000,
    "rpm": 60,
    "max_concurrency": 2,
    "allowed_models": [
      "marguerite-m-lite"
    ],
    "asset_visibility": [
      "public",
      "private"
    ],
    "channel_scope": "shared",
    "key_limit": 1
  },
  {
    "_readme": "只读导出物：全部字段由 scripts/gen-website-tiers.py 从真值（DB / /api/license-tiers）生成；禁止手改，下次生成会覆盖。权益语义只认后台 features / feature_keys。",
    "id": "professional",
    "name": "专业",
    "summary": "专业档：高级模型白名单、120 RPM、双密钥；首版定价 59 元，可在后台调整。",
    "price": 59,
    "currency": "CNY",
    "scope": "individual",
    "note": "档位、价格与权益来自后台配置；以账户中心实际开通状态为准",
    "features": [
      "800 万 token / 月",
      "120 RPM · 双密钥",
      "私有市场与高级工具"
    ],
    "feature_keys": [
      "workbench.chat",
      "workbench.tools.shell",
      "workbench.export.pdf",
      "workbench.tools.browser",
      "workbench.models.premium",
      "workbench.agents.multi",
      "market.private.read",
      "market.private.download"
    ],
    "included": [
      "800 万 token / 月",
      "120 RPM · 双密钥",
      "私有市场与高级工具"
    ],
    "paid_addons": [],
    "limits": [
      "不含组织可见性资产（organization.workspace；服务尚未启用）"
    ],
    "unavailable_features": [],
    "mit_disclaimer": "Rust/Python 内核依旧 MIT，任何人可自由编译使用；付费只针对云端推理与额度服务，不是软件本体，不改变本地软件授权；可购买性以账户中心实际订单状态为准。",
    "member_boundary": {
      "min": null,
      "max": null,
      "min_inclusive": true,
      "max_inclusive": false
    },
    "token_quota": 8000000,
    "rpm": 120,
    "max_concurrency": 4,
    "allowed_models": [
      "marguerite-m-lite"
    ],
    "asset_visibility": [
      "public",
      "private"
    ],
    "channel_scope": "shared",
    "key_limit": 2
  },
  {
    "_readme": "只读导出物：全部字段由 scripts/gen-website-tiers.py 从真值（DB / /api/license-tiers）生成；禁止手改，下次生成会覆盖。权益语义只认后台 features / feature_keys。",
    "id": "small_organization",
    "name": "小型组织（≤20 人，含）",
    "summary": "按自然人成员数计，≤20 人（含）；首版定价 199 元，可在后台调整；未提供组织/成员工作区功能",
    "price": 199,
    "currency": "CNY",
    "scope": "organization",
    "note": "档位、价格与权益来自后台配置；以账户中心实际开通状态为准",
    "features": [
      "4000 万 token / 月",
      "组织可见性资产",
      "团队候补，暂不开放自助购买"
    ],
    "feature_keys": [
      "workbench.chat",
      "workbench.tools.shell",
      "workbench.export.pdf",
      "workbench.tools.browser",
      "workbench.models.premium",
      "workbench.agents.multi",
      "market.private.read",
      "market.private.download",
      "organization.workspace"
    ],
    "included": [
      "4000 万 token / 月",
      "组织可见性资产",
      "团队候补，暂不开放自助购买"
    ],
    "paid_addons": [],
    "limits": [],
    "unavailable_features": [
      "组织可见性资产（organization.workspace）当前未提供"
    ],
    "mit_disclaimer": "Rust/Python 内核依旧 MIT，任何人可自由编译使用；付费只针对云端推理与额度服务，不是软件本体，不改变本地软件授权；可购买性以账户中心实际订单状态为准。",
    "member_boundary": {
      "min": 1,
      "max": 20,
      "min_inclusive": true,
      "max_inclusive": true
    },
    "member_boundary_note": "成员数按自然人成员数计：≤20 人（含 20）归小型组织；>20 人归企业；不按账号数/席位浮动，也不按并发数。",
    "token_quota": 40000000,
    "rpm": 300,
    "max_concurrency": 8,
    "allowed_models": [
      "*"
    ],
    "asset_visibility": [
      "public",
      "private",
      "organization"
    ],
    "channel_scope": "shared",
    "key_limit": 5
  },
  {
    "_readme": "只读导出物：全部字段由 scripts/gen-website-tiers.py 从真值（DB / /api/license-tiers）生成；禁止手改，下次生成会覆盖。权益语义只认后台 features / feature_keys。",
    "id": "enterprise",
    "name": "企业（>20 人）",
    "summary": "按自然人成员数计，>20 人；首版定价待定（null），可在后台调整；仅作授权展示；未提供组织/成员工作区功能",
    "price": null,
    "currency": "CNY",
    "scope": "organization",
    "note": "档位、价格与权益来自后台配置；以账户中心实际开通状态为准",
    "features": [
      "2 亿 token 起",
      "专属渠道与合同价",
      "仅登记与人工开通"
    ],
    "feature_keys": [
      "workbench.chat",
      "workbench.tools.shell",
      "workbench.export.pdf",
      "workbench.tools.browser",
      "workbench.models.premium",
      "workbench.agents.multi",
      "market.private.read",
      "market.private.download",
      "organization.workspace"
    ],
    "included": [
      "2 亿 token 起",
      "专属渠道与合同价",
      "仅登记与人工开通"
    ],
    "paid_addons": [],
    "limits": [],
    "unavailable_features": [
      "组织可见性资产（organization.workspace）当前未提供"
    ],
    "mit_disclaimer": "Rust/Python 内核依旧 MIT，任何人可自由编译使用；付费只针对云端推理与额度服务，不是软件本体，不改变本地软件授权；可购买性以账户中心实际订单状态为准。",
    "member_boundary": {
      "min": 21,
      "max": null,
      "min_inclusive": true,
      "max_inclusive": false
    },
    "member_boundary_note": "成员数按自然人成员数计：≤20 人（含 20）归小型组织；>20 人归企业；不按账号数/席位浮动，也不按并发数。",
    "token_quota": 200000000,
    "rpm": 600,
    "max_concurrency": 16,
    "allowed_models": [
      "*"
    ],
    "asset_visibility": [
      "public",
      "private",
      "organization"
    ],
    "channel_scope": "dedicated",
    "key_limit": -1
  }
]
};
  if (typeof module === 'object' && module.exports) module.exports = config;
  else root.MARGUERITE_SITE_CONFIG = config;
}(typeof globalThis !== 'undefined' ? globalThis : this));
