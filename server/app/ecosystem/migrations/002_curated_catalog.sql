-- 编辑精选：真实可打开的作品页 + 可交付源码包。
-- 与旧 demo 数据不同：作者为平台编辑工作室，链接指向公开发布路径，状态 active，
-- 不伪造销量/评分；featured 仅表示编辑推荐，不作为交易指标。
INSERT OR IGNORE INTO eco_creators
    (id, user_id, email, display_name, kind, status, country, payout_method,
     payout_account_masked, tax_id_masked, commission_bps, rating, sales_count,
     verified_at, created_at)
VALUES
    ('ecr_curated_studio', '', 'curated@marguerite.studio', 'Marguerite 编辑精选',
     'studio', 'verified', 'CN', '', '', '', 2000, 0, 0,
     '2026-11-23T10:00:00+08:00', '2026-11-23T10:00:00+08:00');

INSERT OR IGNORE INTO eco_listings
    (id, creator_id, kind, title, slug, summary, description, cover_style, tags_json,
     external_url, preview_url, license_terms, pricing_model, price_cents, currency,
     iap_json, game_json, work_json, status, featured, is_demo, rating, rating_count,
     sales_count, version, min_client, sha256, size_bytes, published_at, created_at, updated_at)
VALUES
    ('eitem_curated_quartz', 'ecr_curated_studio', 'work',
     '石英 · 运营仪表盘原型',
     'quartz-ops-dashboard',
     '一块能讲清楚业务的深色数据界面：KPI、趋势、漏斗、留存与商品表都在同一套节奏里。',
     '石英是一份可直接打开的单文件运营仪表盘原型。它不依赖图表库或外部字体，用 CSS 栅格与内联 SVG 画出趋势，所有数据在浏览器内计算。'
     || char(10) || char(10) ||
     '适合用作 SaaS 后台、增长团队周报或数据产品投标的概念稿。页面包含总览、增长、收入、留存、漏斗、商品与权限七个分区，移动端自动折叠侧栏。'
     || char(10) || char(10) ||
     '你会得到：完整 HTML 源码、可替换的演示数据、清晰的分区结构，以及一份说明如何接入真实 API 的 README（在源码包内）。',
     'violet', '["仪表盘","数据可视化","SaaS","深色界面"]',
     'https://kljyouth1.github.io/Marguerite/works/quartz.html',
     'https://kljyouth1.github.io/Marguerite/works/quartz.html',
     'personal', 'free', 0, 'CNY', '{}', '{}',
     '{"experience":"interactive","license":"personal","format":"html","responsive":true}',
     'active', 1, 0, 0, 0, 0, '1.0.0', '0.2.0', '', 0,
     '2026-11-23T10:00:00+08:00', '2026-11-23T10:00:00+08:00', '2026-11-23T10:00:00+08:00'),

    ('eitem_curated_greenhouse', 'ecr_curated_studio', 'work',
     '花房 · 品牌识别系统',
     'greenhouse-identity',
     '从一枚八瓣母题长出来的视觉系统：标志网格、奶油纸色、墨绿与一点珊瑚。',
     '花房是一份完整的品牌识别落地页：先给出标志的几何规则，再展示色彩、字体、包装、社媒与门店物料。'
     || char(10) || char(10) ||
     '整页只有一个 HTML 文件，排版使用系统字体与内联样式，打开即用。它适合作为品牌提案、设计系统课程作业或小型工作室官网的起点。'
     || char(10) || char(10) ||
     '所有品牌名称与文案均为演示内容；替换成你的项目时，不需要动布局。',
     'jade', '["品牌识别","视觉系统","标志设计","单页站点"]',
     'https://kljyouth1.github.io/Marguerite/works/greenhouse.html',
     'https://kljyouth1.github.io/Marguerite/works/greenhouse.html',
     'personal', 'free', 0, 'CNY', '{}', '{}',
     '{"experience":"interactive","license":"personal","format":"html","responsive":true}',
     'active', 0, 0, 0, 0, 0, '1.0.0', '0.2.0', '', 0,
     '2026-11-23T10:00:00+08:00', '2026-11-23T10:00:00+08:00', '2026-11-23T10:00:00+08:00'),

    ('eitem_curated_mist', 'ecr_curated_studio', 'work',
     '雾岛 · 交互叙事场景',
     'mist-island-narrative',
     '一座会随滚动呼吸的雾中岛屿：轻量视差、章节式叙事，没有视频与外部依赖。',
     '雾岛是一份交互叙事场景原型。它用 CSS 渐变、变换与少量 JavaScript 做出雾气、潮汐与章节切换，整页控制在十几 KB。'
     || char(10) || char(10) ||
     '适合作为游戏官网、世界观预告、展览导览或互动文章的骨架。结构清楚，所有场景文案集中在一处，替换成本低。'
     || char(10) || char(10) ||
     '页面不请求任何第三方资源，离线也能完整浏览。',
     'ocean', '["交互叙事","视差","场景设计","离线可用"]',
     'https://kljyouth1.github.io/Marguerite/works/mist-island.html',
     'https://kljyouth1.github.io/Marguerite/works/mist-island.html',
     'personal', 'free', 0, 'CNY', '{}', '{}',
     '{"experience":"interactive","license":"personal","format":"html","responsive":true}',
     'active', 1, 0, 0, 0, 0, '1.0.0', '0.2.0', '', 0,
     '2026-11-23T10:00:00+08:00', '2026-11-23T10:00:00+08:00', '2026-11-23T10:00:00+08:00'),

    ('eitem_curated_vol1', 'ecr_curated_studio', 'design',
     'Marguerite 作品源码精选 · 第一辑',
     'curated-works-vol1',
     '三件单文件精品源码打包：运营仪表盘、品牌识别系统与交互叙事场景，附使用说明与许可。',
     '第一辑收录三件可直接打开的作品源码，均为无构建、无外部依赖的单文件 HTML：'
     || char(10) || char(10) ||
     '01 石英 · 运营仪表盘原型：深色数据界面与七个业务分区。' || char(10) ||
     '02 花房 · 品牌识别系统：标志网格、色彩与应用示例。' || char(10) ||
     '03 雾岛 · 交互叙事场景：轻量视差与章节式叙事。'
     || char(10) || char(10) ||
     '压缩包内含 README、许可说明与全部源码。购买后获得个人、非独占、不可转售的使用许可，最多 3 台设备；可修改用于个人或受雇工作交付。'
     || char(10) || char(10) ||
     '这不是素材拼盘：三件作品都有完整结构、响应式布局和可替换的演示数据。',
     'amber', '["源码包","前端模板","作品集","可商用交付"]',
     'https://kljyouth1.github.io/Marguerite/downloads/marguerite-curated-works-vol1.zip',
     '',
     'personal', 'one_time', 3900, 'CNY', '{}', '{}',
     '{"experience":"download","license":"personal","format":"zip","contents":3}',
     'active', 1, 0, 0, 0, 0, '1.0.0', '0.2.0',
     '629d87b52ee023fa6e3f41fcdfd7d5aaeaff14ca900cfdcf63c928d159643007', 14792,
     '2026-11-23T10:00:00+08:00', '2026-11-23T10:00:00+08:00', '2026-11-23T10:00:00+08:00');

INSERT OR IGNORE INTO eco_listing_versions
    (id, listing_id, version, changelog, external_url, sha256, size_bytes, min_client, created_at)
VALUES
    ('evers_curated_quartz_100', 'eitem_curated_quartz', '1.0.0',
     '首个公开版本：七个分区、响应式布局、无外部依赖。',
     'https://kljyouth1.github.io/Marguerite/works/quartz.html', '', 0, '0.2.0',
     '2026-11-23T10:00:00+08:00'),
    ('evers_curated_greenhouse_100', 'eitem_curated_greenhouse', '1.0.0',
     '首个公开版本：标志网格、色彩系统与应用示例。',
     'https://kljyouth1.github.io/Marguerite/works/greenhouse.html', '', 0, '0.2.0',
     '2026-11-23T10:00:00+08:00'),
    ('evers_curated_mist_100', 'eitem_curated_mist', '1.0.0',
     '首个公开版本：雾气候场、章节切换与离线浏览。',
     'https://kljyouth1.github.io/Marguerite/works/mist-island.html', '', 0, '0.2.0',
     '2026-11-23T10:00:00+08:00'),
    ('evers_curated_vol1_100', 'eitem_curated_vol1', '1.0.0',
     '第一辑：三件单文件作品、README 与个人许可。',
     'https://kljyouth1.github.io/Marguerite/downloads/marguerite-curated-works-vol1.zip',
     '629d87b52ee023fa6e3f41fcdfd7d5aaeaff14ca900cfdcf63c928d159643007', 14792, '0.2.0',
     '2026-11-23T10:00:00+08:00');