INSERT OR IGNORE INTO license_tiers
    (id, name, price_cents, currency, scope, features_json, feature_keys_json, note, min_members, max_members, sort_order)
VALUES
    ('personal_noncommercial', '个人非商用', 0, 'CNY', 'individual', '["本地单引擎", "个人工作区", "社区更新"]', '[]', '个人非商用授权展示；不含支付或激活', NULL, NULL, 10),
    ('personal_commercial', '个人商用', 3900, 'CNY', 'individual', '["个人非商用全部展示能力", "个人商用授权展示位"]', '["market.private.read", "market.private.download", "support.commercial"]', '个人商用授权展示；价格待所有者确认，不含支付或激活', NULL, NULL, 20),
    ('small_organization', '小型组织（≤20 人，含）', 19900, 'CNY', 'organization', '["组织资产可见性展示位", "不超过 20 名自然人成员"]', '["market.private.read", "market.private.download", "support.commercial", "organization.workspace"]', '按自然人成员数计，≤20 人（含）；价格待所有者确认；未提供组织/成员工作区功能', 1, 20, 30),
    ('enterprise', '企业（>20 人）', NULL, 'CNY', 'organization', '["小型组织档全部展示能力", "超过 20 名自然人成员"]', '["market.private.read", "market.private.download", "support.commercial", "organization.workspace"]', '按自然人成员数计，>20 人；价格待定，仅作授权展示；未提供组织/成员工作区功能', 21, NULL, 40);

UPDATE license_tiers SET feature_keys_json='[]' WHERE id='personal_noncommercial';
UPDATE license_tiers SET feature_keys_json='["market.private.read", "market.private.download", "support.commercial"]' WHERE id='personal_commercial';
UPDATE license_tiers SET feature_keys_json='["market.private.read", "market.private.download", "support.commercial", "organization.workspace"]' WHERE id IN ('small_organization', 'enterprise');

INSERT OR IGNORE INTO campaigns
    (id, title, start, end, visible_pages_json, scope, note, created_at)
VALUES
    ('site-example-2026-11', '官网活动示例', '2026-11-01T00:00:00+08:00', '2026-12-31T23:59:59+08:00', '["/index.html"]', 'all', '示例，待所有者确认', '2026-11-03T00:00:00+08:00');
