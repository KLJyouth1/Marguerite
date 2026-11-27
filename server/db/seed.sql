INSERT OR IGNORE INTO license_tiers
    (id, name, price_cents, currency, scope, features_json, feature_keys_json, note, min_members, max_members, sort_order)
VALUES
    ('personal_noncommercial', '个人非商用', 0, 'CNY', 'individual', '["本地 BYOK", "个人工作区", "社区更新"]', '[]', '个人非商用：0 元；本地 BYOK，不含平台模型网关；可在后台调整', NULL, NULL, 10),
    ('personal_commercial', '个人商用', 3900, 'CNY', 'individual', '["个人商用授权", "300 万 token / 月", "60 RPM · 单密钥"]', '["market.private.read", "market.private.download"]', '个人商用：首版定价 39 元/月，含 300 万 token、60 RPM；可在后台调整', NULL, NULL, 20),
    ('small_organization', '小型组织（≤20 人，含）', 19900, 'CNY', 'organization', '["4000 万 token / 月", "组织可见性资产", "团队候补，暂不开放自助购买"]', '["market.private.read", "market.private.download", "organization.workspace"]', '团队候补：首版展示价 199 元/月，含 4000 万 token；成员邀请与席位尚未提供；organization.workspace 仅控制组织资产可见性；暂不开放自助购买', 1, 20, 30),
    ('enterprise', '企业（>20 人）', NULL, 'CNY', 'organization', '["2 亿 token 起", "专属渠道与合同价", "仅登记与人工开通"]', '["market.private.read", "market.private.download", "organization.workspace"]', '企业：合同价，价格待定；含 2 亿 token 起；仅登记与人工开通，不开放自助购买', 21, NULL, 40);

-- 注意：此处曾有三条无条件 UPDATE 回写 feature_keys_json。它们与上面 INSERT 的
-- VALUES 完全重复，且在启动自动迁移时会把后台改过的档位权益冲掉，已移除。
-- seed 只允许 INSERT OR IGNORE（见 app/site_migrate.py::_assert_seed_is_idempotent）。

INSERT OR IGNORE INTO campaigns
    (id, title, start, end, visible_pages_json, scope, note, created_at)
VALUES
    ('site-example-2026-11', '官网活动示例', '2026-11-01T00:00:00+08:00', '2026-12-31T23:59:59+08:00', '["/index.html"]', 'all', '示例，待所有者确认', '2026-11-03T00:00:00+08:00');
