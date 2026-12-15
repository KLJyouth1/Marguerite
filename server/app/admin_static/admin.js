(() => {
  'use strict';
  /* 星辰与金额、ID 展示宽度的换算口径：集中命名，避免页面里散落裸数字。 */
  const STARS_PER_UNIT = 1000;
  const ID_PREVIEW_CHARS = 12;
  let csrf = '';
  let adminRole = '';
  let current = 'overview';
  let editingCampaign = null;
  let editingPlan = null;
  let editingModelId = '';
  let editingChannelId = '';
  let editingBonus = null;
  let overviewRange = 30;
  let overviewMetric = 'revenue';
  let usageDays = 30;
  let usageOrg = '';
  let mcpStatus = 'pending';
  let mcpRows = [];
  let mcpRequestSeq = 0;
  let mcpPolicyNotice = null;
  const mcpPolicyCache = new Map();
  // 仅保存当前页面的一次性响应；不写 localStorage、URL、审计或列表。
  let mcpSecretResults = [];
  let paletteIndex = 0;
  let paletteMatches = [];
  const $ = (id) => document.getElementById(id);
  const UI = window.AdminUI || {};
  // 内联脚本（支付配置卡等）需要与 admin.js 共用同一枚 CSRF，避免 cookie 会话写操作 403。
  if (window.AdminUI) window.AdminUI.getCsrf = () => csrf;
  const esc = (v) => String(v ?? '').replace(/[&<>"']/g, (ch) => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[ch]));
  const num = (v) => Number.isFinite(Number(v)) ? Number(v).toLocaleString('zh-CN') : (v ?? '');
  const clip = (v, wide = false) => `<span class="au-clip${wide ? ' wide' : ''}" title="${esc(v)}">${esc(v)}</span>`;
  const bytes = (v) => {
    const n = Number(v || 0);
    if (!Number.isFinite(n) || n <= 0) return '0 B';
    const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB'];
    const i = Math.min(units.length - 1, Math.floor(Math.log(n) / Math.log(1024)));
    const scaled = n / (1024 ** i);
    return `${i ? scaled.toFixed(1) : scaled} ${units[i]}${i ? `<span class="hint">（${num(n)} B）</span>` : ''}`;
  };
  const stateCard = (opts) => (UI.stateCard ? UI.stateCard(opts) : `<div class="empty">${esc(opts.title || '')}</div>`);
  const errorCard = (err, retryId) => {
    const info = UI.errorInfo ? UI.errorInfo(err) : {title: err?.message || '操作失败', hint: '', detail: ''};
    return stateCard({kind: 'error', title: info.title, hint: info.hint, detail: info.detail,
      actions: retryId ? [{id: retryId, label: '重试'}] : []});
  };
  function mcpErrorText(err) {
    const code = String(err?.code || '').trim();
    const message = String(err?.serverMessage || err?.message || '').trim();
    if (code && message && code !== message) return `${code} · ${message}`;
    return message || code || '未知错误';
  }
  function mcpErrorCard(err, retryId = '') {
    return stateCard({kind:'error', title:'MCP 管理请求失败', hint:'服务端未接受本次操作；请保留以下 code/message，刷新后核对状态再重试。',
      detail:mcpErrorText(err), actions:retryId ? [{id:retryId,label:'重新加载'}] : []});
  }
  const GITHUB_ICON = '<path d="M12 2a10 10 0 0 0-3.2 19.5c.5.1.7-.2.7-.5v-1.7c-2.8.6-3.4-1.4-3.4-1.4-.5-1.2-1.1-1.5-1.1-1.5-.9-.6.1-.6.1-.6 1 .1 1.5 1 1.5 1 .9 1.6 2.4 1.1 3 .9.1-.7.4-1.1.6-1.4-2.2-.3-4.6-1.1-4.6-5 0-1.1.4-2 1-2.7-.1-.2-.4-1.2.1-2.6 0 0 .8-.3 2.7 1a9.4 9.4 0 0 1 5 0c1.9-1.3 2.7-1 2.7-1 .5 1.4.2 2.4.1 2.6.6.7 1 1.6 1 2.7 0 3.9-2.4 4.7-4.6 5 .4.3.7.9.7 1.9V21c0 .3.2.6.7.5A10 10 0 0 0 12 2z"/>';
  const ICONS = {
    overview: '<rect x="3" y="3" width="7" height="7" rx="1"/><rect x="14" y="3" width="7" height="7" rx="1"/><rect x="3" y="14" width="7" height="7" rx="1"/><rect x="14" y="14" width="7" height="7" rx="1"/>',
    campaigns: '<path d="M4 10v4a2 2 0 0 0 2 2h1l9 4V4L7 8H6a2 2 0 0 0-2 2Z"/><path d="M7 16 8 21h3l-1-5"/>',
    applications: '<path d="M4 5h16v14H4z"/><path d="M4 7l8 6 8-6"/>',
    mcpdev: '<path d="M8 4 3 12l5 8M16 4l5 8-5 8M14 4l-4 16"/>',
    coupons: '<path d="M3 9a2 2 0 0 0 0 4v5h18v-5a2 2 0 0 1 0-4V4H3z"/><path d="M12 7v2M12 12v2M12 17v1"/>',
    trials: '<circle cx="12" cy="12" r="8"/><path d="M12 8v4l3 2"/>',
    users: '<circle cx="9" cy="8" r="3"/><path d="M3 20a6 6 0 0 1 12 0"/><path d="M16 5a3 3 0 0 1 0 6M18 20a5 5 0 0 0-3-4"/>',
    tiers: '<path d="m12 3 9 5-9 5-9-5z"/><path d="m3 13 9 5 9-5M3 17l9 5 9-5"/>',
    mtusers: '<circle cx="8" cy="9" r="3"/><circle cx="17" cy="8" r="2.5"/><path d="M2 20a6 6 0 0 1 12 0M14 20a5 5 0 0 1 8-4"/>',
    balances: '<rect x="3" y="6" width="18" height="13" rx="2"/><path d="M3 10h18M16 15h2"/>',
    billing: '<path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/>',
    orders: '<path d="M6 3h12v18l-3-2-3 2-3-2-3 2z"/><path d="M9 8h6M9 12h6"/>',
    plans: '<path d="m12 3 8 4.5v9L12 21l-8-4.5v-9z"/><path d="m4 7.5 8 4.5 8-4.5M12 12v9"/>',
    assets: '<path d="M4 7l8-4 8 4-8 4z"/><path d="m4 7 8 4 8-4v10l-8 4-8-4z"/><path d="M12 11v10"/>',
    email: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m3 7 9 6 9-6"/>',
    emailtpl: '<path d="M6 3h9l5 5v13H6z"/><path d="M14 3v6h6M9 13h6M9 17h6"/>',
    stats: '<path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/>',
    siteinfo: '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3.5 3 14 0 18M12 3c-3 3.5-3 14 0 18"/>',
    empty: '<path d="M4 13h4l2 3h4l2-3h4"/><path d="M4 13v5a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5"/><path d="M5 13l1.5-8h11L19 13"/>',
    payment: '<rect x="2" y="5" width="20" height="14" rx="2"/><path d="M2 10h20M6 15h4"/>',
    features: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
    audit: '<path d="M12 3 4 6v6c0 5 3.5 8 8 9 4.5-1 8-4 8-9V6z"/><path d="m8.5 12 2.5 2.5 4.5-5"/>',
    backup: '<ellipse cx="12" cy="5" rx="8" ry="3"/><path d="M4 5v6c0 1.7 3.6 3 8 3s8-1.3 8-3V5M4 11v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6"/>',
    deploy: '<path d="M5 15c-1.5 1.5-2 5-2 5s3.5-.5 5-2"/><path d="M13 3c3 0 7 2 8 6-3 1-6 1-8-1s-2-5-1-7z"/><circle cx="14.5" cy="9.5" r="1.5"/>',
    ops: '<path d="M12 2a10 10 0 1 0 10 10"/><path d="M12 12l6-4"/><circle cx="12" cy="12" r="2"/>',
    github: GITHUB_ICON,
    models: '<path d="M4 7h16M4 12h16M4 17h16"/><circle cx="7" cy="7" r="1.2"/><circle cx="12" cy="12" r="1.2"/><circle cx="17" cy="17" r="1.2"/>',
    usage: '<path d="M4 18V9M9 18V5M14 18v-6M19 18v-9"/><path d="M3 21h18"/>',
    rewards: '<path d="m12 3 2.6 5.3 5.9.9-4.3 4.1 1 5.9-5.2-2.8-5.2 2.8 1-5.9L3.5 9.2l5.9-.9z"/>',
    economy: '<circle cx="12" cy="12" r="8"/><path d="M9 9h6v6H9zM12 4v16"/>',
    entitlements: '<path d="M4 7h16v4a2 2 0 0 0 0 4v4H4v-4a2 2 0 0 0 0-4z"/><path d="M12 7v12M9 7a3 3 0 1 1 3-3 3 3 0 1 1 3 3"/>',
    guide: '<path d="M5 4h11a3 3 0 0 1 3 3v13H8a3 3 0 0 1-3-3z"/><path d="M8 4v16M11 8h5M11 12h5"/>',
    admins: '<circle cx="9" cy="8" r="3"/><path d="M3 20a6 6 0 0 1 12 0"/><path d="M17 8h4M19 6v4"/><path d="m16 16 1.6 1.6L21 14"/>',
    eco: '<path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/><path d="m3 7 5-4 5 5 6-5"/>'
  };
  const NAV_GROUPS = [
    {label: '开始', items: ['guide', 'overview']},
    {label: '超脑', items: [{label: '超脑 · 值班面板', href: '/admin/guardian.html', icon: 'security'}, {label: '超脑 · 工单与申诉', href: '/receipt/admin', icon: 'receipt'}]},
    {label: '模型与商业', items: ['models', 'usage', 'economy', 'rewards', 'entitlements', 'plans', 'orders', 'billing']},
    {label: '用户与权益', items: ['mtusers', 'users', 'tiers', 'balances', 'applications', 'mcpdev', 'coupons', 'trials']},
    {label: '内容与站点', items: ['campaigns', 'assets', 'email', 'emailtpl', 'stats']},
    {label: '生态与后台', items: ['eco', 'admins']},
    {label: '系统', items: ['payment', 'receipt', 'features', 'audit', 'backup', 'deploy', 'ops', 'github', 'security']}
  ];
  const icon = (name) => `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name] || ICONS.overview}</svg>`;
  const views = {
    guide: {title:'管理员上手指南', eyebrow:'START HERE / 三步', description:'日常运营只在这个总控台完成：接入模型、上架定价、发权益、看成本。生态、市场、网关与商业后台都已收进这里。', empty:'暂无指南。', fields:[['接入','一个表单同时写上游渠道与对外模型身份'],['上架','检查价格与路由后一键发布'],['运营','套餐每月星辰、重置卡、输入/输出成本'],['后台身份','超管在此创建管理员并签发 168 位密钥文件']], operations:'按三步卡片进入对应分区；不需要在多个域名或独立后台之间切换。'},
    eco: {title:'生态运营', eyebrow:'ECOSYSTEM / EMBEDDED', description:'作品审核、交付、结算与异常对局已并入统一后台；底层接口仍要求同一管理员完整会话。', empty:'生态运营台加载失败。', fields:[], operations:''},
    admins: {title:'管理员与密钥', eyebrow:'OWNER ONLY / TWO FACTOR', description:'只有 owner 能创建/停用管理员、重置口令和轮换 168 位密钥。新密钥明文只显示一次，数据库只保存 PBKDF2 哈希。', empty:'暂无管理员账号。', fields:[['账号','用户名、角色、口令；口令只是第一因子'],['密钥','168 位文件；生成/轮换后旧会话立即失效'],['审计','创建、停用、重置、轮换全部写入 admin_audit']], operations:'创建管理员、下载一次性密钥文件、停用账号、重置口令、轮换密钥。'},
    models: {title:'模型接入与上架', eyebrow:'MODEL FLOW / ONE FORM', description:'渠道、对外身份与价格保存为一条事务；上游名只在管理员侧出现，对外只暴露 public_id。', empty:'还没有接入模型。使用上方表单接入第一个模型。', fields:[['上游渠道','provider、base_url；API Key 可后台加密保存，也可引用服务器环境变量'],['对外身份','public_id、展示名、版本、上下文与能力'],['价格与上架','输入/输出/缓存单价（元/百万 token）；可保存为草稿或立即上架']], operations:'接入、编辑模型、编辑渠道、补录/轮换密钥、探测、上架、下架；未接渠道的模型不允许上架。'},
    usage: {title:'成本与用量', eyebrow:'FINANCE / INPUT vs OUTPUT', description:'按输入、缓存、输出与推理 token 拆开看成本；实际结算金额来自账本，估算与结算差额单独列出。', empty:'当前区间没有网关用量。产生真实调用后出现。', fields:[['输入 token','prompt_tokens，含缓存命中部分'],['输出 token','completion_tokens，含推理 token 明细'],['成本','输入成本、输出成本、实际结算、差额'],['导出','按当前筛选导出 CSV，交给财务做成本模型']], operations:'切换区间与组织、查看按日/模型/组织聚合、导出 CSV。'},
    economy: {title:'游戏经济与积分', eyebrow:'ECONOMY / ONE-WAY POINTS', description:'余额/直接支付购买积分的比例、最小额、每日上限、笔数限制，以及游戏产出与反作弊阈值都在这里调整；保存后即时生效并写审计。', empty:'经济配置读取失败。', fields:[], operations:''},
    rewards: {title:'星辰与重置卡', eyebrow:'STARS / RESET CARDS', description:'星辰是组织积分：签到、套餐月度赠送、后台补发都进入同一本账。重置卡把本期已用额度写回授予量。', empty:'还没有星辰或重置卡记录。', fields:[['每月赠送','套餐每月赠送星辰与重置卡张数，支付成功时发放'],['星辰补发','按组织补发积分，写账本与审计'],['重置卡','批量生成一次性口令，明文只展示一次'],['兑付','账户侧输入口令，恢复本期已用额度']], operations:'设置套餐月度赠送、补发星辰、发放/作废重置卡、查看账本。'},
    entitlements: {title:'权益编排', eyebrow:'权益与发放', description:'按档位配置额度重置节奏、设备上限与超限处置、重置卡数量与发放节奏；再按人群一键发卡、按充值金额配置赠送。所有写入都回读并留审计。', empty:'暂无档位、人群或充值送规则。', fields:[['额度节奏','额度按日/周/月自动重置；重置卡按自然周期、间隔或滚动窗口发放'],['设备边界','设备上限与超限处置（拒绝新设备 / 淘汰最早一台）按档位配置'],['周期发卡','按「档位+周期键」幂等；可一键补发所有到期周期'],['群体发卡','先预览命中组织，再一次性发放；明文口令只出现一次'],['充值送','单笔实付满多少送星辰/重置卡，幂等键防重复']], operations:'编辑档位权益、补发所有到期周期卡、按档位发本周期卡、按人群发卡、增删充值送规则。'},
    receipt: {title:'收款核验风控', eyebrow:'RECEIPT / FRAUD CONTROL', description:'微信收款小票的视觉核验、规则裁决与人工放行。与官网套餐付款、账户中心积分购买是同一个服务；本页用你的控制台会话直接授权，不再要第二套口令。', empty:'收款核验服务未响应。', fields:[['订单','金额、备注码、有效期；每单都有一个唯一备注码'],['核验','视觉读字段 → 确定性规则 → 权威查单或人工放行'],['放行','只有人工放行或官方回调落地才 APPROVED，钱到了才算']], operations:'看 KPI/趋势/裁决分布、处理待复核队列、维护商户收款码。'},
    overview: {title:'运营概览', eyebrow:'OVERVIEW / LIVE', description:'官网、组织、订单、权益与对账的同一张事实表。所有数字都来自接口回读。', empty:'暂无运营数据。', fields:[['成交','已支付订单金额与区间趋势'],['待办','待支付、待审申请与对账差异'],['系统','支付渠道、站点活动与下载计数']], operations:'查看概览、切换 7/30/90 天区间、刷新真实数据。'},
    campaigns: {title:'活动管理', description:'服务端可写副本同步到 data/campaigns.json；公开接口只返回窗口内且页面、受众匹配的活动。', empty:'暂无活动。使用上方表单创建第一条活动。', fields:[['id / title','唯一标识与展示标题'],['start / end','ISO8601 +08:00，且 end > start'],['scope','individual / organization / all'],['visible_pages','官网页面白名单内的路径数组']], operations:'新建、编辑、删除；列表为空时展示空态。'},
    tiers: {title:'授权四档', description:'维护官网四档展示与可激活状态；吊销档位后，新激活与在线续期会被拒绝，已签发凭证仅以 exp 判断离线有效期。', empty:'授权档位为空；请检查 db/seed.sql 初始化结果。', fields:[['name / price','展示名称与 CNY 展示价；企业价可为 null'],['scope','适用受众'],['features / note','签名能力载荷与所有者确认备注']], operations:'选择档位并编辑保存；可吊销档位，操作写入审计。'},
    users: {title:'用户与授权', description:'授权用户与后台管理员分表分权；创建用户、调整四档授权、吊销授权均调用真实接口并写审计。', empty:'暂无授权用户。使用上方表单创建账号并分配档位。', fields:[['email / password','授权账号与登录口令，不进入管理员表'],['tier_id','四档授权之一，与 admin_role 无关'],['license_status','active / revoked']], operations:'创建用户、改档、吊销；账号口令可激活并获取签名 entitlement。'},
    assets: {title:'资产上传与审核', description:'上传默认 public 且进入 pending；审核后仍按 visibility 逐请求校验 entitlement。下载前再次核对磁盘 SHA256。', empty:'暂无资产。上传真实 bundle 后会出现在审核队列。', fields:[['file','≤200 MiB，.marguerite-bundle / .zip'],['metadata','id、kind、license、min_kernel、name、version、description'],['status / visibility','审核状态与 public / private / organization']], operations:'上传、批准、拒绝、设置可见性；私有读取与下载分别要求对应 feature key。'},
    stats: {title:'下载与统计', description:'计数直接来自 SQLite，不使用估算；IP 与 User-Agent 只保存加盐摘要。', empty:'暂无下载记录。资产公开下载后，这里会出现真实记录。', fields:[['assets_total','全部资产记录数'],['downloads_total','通过哈希校验的下载次数'],['campaigns_active','当前时间窗口内活动数']], operations:'查看汇总与最近 200 条下载。'},
    siteinfo: {title:'站点信息', description:'ICP 备案号、页脚联系方式与代码签名安排的唯一收口；未填的项前台不显示、不编造。证书只登记“安排”，不代表当前已发布安装包已签名。', empty:'尚未填写站点信息；页脚不显示备案号与联系方式，下载页只保留“未签名、请核对 SHA-256”提示。', fields:[['icp_number','ICP 备案号，例如 京ICP备12345678号-1；留空表示未备案'],['contact_email / contact_qq / contact_wechat / contact_phone / contact_address','页脚联系方式；只填要公开的项'],['provider / cert_path / thumbprint / expiry','代码签名安排：提供方、证书文件服务器路径、指纹、到期日'],['status','派生状态：未配置 / 已配置 / 证书文件不存在 / 证书即将过期 / 证书已过期']], operations:'分别保存 ICP 备案号、页脚联系方式、代码签名安排；保存后须重启后端生效。'},
    email: {title:'邮件配置与发送记录', description:'SMTP 未配置时发送返回 SMTP_NOT_CONFIGURED；营销邮件仅发给当前已同意收件人并带退订链接。', empty:'暂无发送记录。每次成功、未配置或失败都会追加记录。', fields:[['host / port / TLS','SMTP 连接参数'],['username / password','账号与仅写入 .env 的密码'],['from / reply_to','发件人与回信地址'],['type','注册验证、审核通知、邀请码、营销']], operations:'保存配置、发送邮件、查看结果与失败原因。'},
    payment: {title:'站点与支付', description:'站点基址可空并立即生效；空值按当前访问地址推导。微信支付参数填全后，前台套餐与账户中心才显示第三方支付。', empty:'尚未配置支付参数；当前不会创建真实支付。', fields:[], operations:''},
    applications: {title:'申请、邀请码与试用', description:'状态机：pending → approved/rejected；审核通过按所选档位生成一次性邀请码，可用于授权激活；试用记录与正式授权分开。', empty:'暂无申请。公开申请入口提交后会出现在这里。', fields:[['application','邮箱、理由、状态、审核备注与通知'],['invite','一次性、7 天有效、可吊销、绑定四档之一'],['trial','兑换后 14 天展示试用记录，不代替正式授权']], operations:'选档审核、发送审核/邀请通知、吊销未使用邀请码、查看试用状态。'},
    mcpdev: {title:'MCP 开发者审核', eyebrow:'OFFICIAL MCP / REVIEW', description:'审核官方 MCP 接入申请、核对风险与用途，并对活动 Key 配置 scopes 和 RPM。批准后仅在当前页面显示一次 Key 与领取 token；邮件由服务端自动发送。', empty:'当前筛选下没有 MCP 申请。', fields:[['申请','用户、邮箱、用途、场景、网站、风险标记与审核备注'],['批准','默认 market.read + account.read；可额外授予 backtest.run / paper.trade，并设置 RPM（0 表示不限）'],['拒绝','必须填写可审计的拒绝原因；已批准申请不能直接改判拒绝'],['活动 Key','仅使用申请的 active_key_id 调整策略；留空的 scope/RPM 保持服务端现值'],['一次性凭据','created=true 时显示 Key 和 claim token；不进入列表、本地存储或日志，关闭后无法再次查看']], operations:'按状态筛选、刷新、查看风险、批准、拒绝、调整活动 Key 权限与 RPM。'},
    plans: {title:'云端计划', description:'云端计划的定价与包含权益；购买后按 order 来源发放，退款时按同一来源回收。', empty:'暂无云端计划；检查 002 迁移与种子数据。', fields:[['code / version','计划标识与版本（订单保存版本快照）'],['price_minor','价格（分）；展示时换算为元'],['features_json','计划包含的能力 key 数组']], operations:'调整价格、启用状态与计划权益；保存后回读校验。'},
    billing: {title:'商业概览', description:'订单、余额、权益与流水的实时汇总；对账不一致会在这里直接列出，不以“成功”掩盖。', empty:'暂无商业数据。创建组织与订单后会出现在这里。', fields:[['counts','组织/用户/订单/权益/试用/优惠码'],['money','已支付总额、已退款、余额负债'],['reconcile','账户余额与借贷分录、配额授予与账本的差异']], operations:'查看概览与对账；所有金额以分存储、以元展示。'},
    mtusers: {title:'用户与组织', description:'云端组织与成员、余额、权益、订单与流水；可充值、调账、调整当前周期额度与密钥 RPM、发放试用与查看能力。', empty:'暂无组织。客户端注册或后台创建后出现。', fields:[['org','组织 ID、名称、状态、owner 邮箱'],['tier','当前档位与四条边界：RPM、并发、模型白名单、资产可见性、渠道归属'],['balance','余额账户（借贷双记，可对账）'],['quota','当前周期授予/已用/硬上限；额度按组织计'],['keys','网关密钥与 RPM；RPM 按密钥计'],['entitlements','来源订单/试用的有效权益'],['features','按组织与用户解析后的能力开关']], operations:'搜索组织、查看详情、充值、调账、调整额度、调整 RPM、发试用、查看流水。'},
    orders: {title:'订单与履约', description:'状态机：待支付 → 已支付 → 已退款；待支付可取消，已支付不可取消。所有跃迁写入回执。', empty:'暂无订单。选择组织并下单，或用沙箱支付推进一步。', fields:[['plan / amount','计划版本快照、原价、优惠、余额抵扣、应付'],['coupon','使用的优惠码与各自减免金额'],['status','created / pending / paid / refunded / cancelled / failed / anomaly'],['receipt','权益发放/回收回执与退款渠道回执']], operations:'后台下单、沙箱支付、退款、取消、查看状态跃迁与回执。'},
    balances: {title:'余额与流水', description:'用户余额按贷方为正；每笔业务同时写借方与贷方分录，幂等键防止重复入账。', empty:'暂无余额账户。充值或下单抵扣后出现。', fields:[['balance','当前余额（分）'],['ledger','entry_group、方向、金额、余额快照、操作者'],['idempotency','重复提交返回已有结果，不二次入账']], operations:'按组织查询余额与流水、充值、调账。'},
    coupons: {title:'优惠码', description:'有效期、总量、单用户次数、互斥组与叠加规则；减免金额按订单金额顺序计算。', empty:'暂无优惠码。创建后会出现在这里。', fields:[['kind / value','percent 为基点（1000=10%），amount 为分'],['limits','total_limit 与 per_user_limit'],['stack','stackable 与 stack_group 控制互斥/叠加']], operations:'创建、停用、试算减免。'},
    trials: {title:'试用与推荐', description:'试用发放配额与能力并带到期时间；到期或撤销时回收配额与能力。推荐奖励在被邀请组织首单支付后入账。', empty:'暂无试用或推荐记录。', fields:[['trial','org、计划快照、起止时间、状态'],['quota','trial 来源的配额授予与回收分录'],['referral','谁邀请谁、奖励金额、是否已入账']], operations:'发放试用、撤销、扫描到期、查看推荐。'},
    features: {title:'能力开关', description:'按组织/用户下发能力开关并留痕；客户端必须调用校验接口，前端隐藏不算控制。', empty:'暂无能力数据。', fields:[['catalog','能力 key 与默认开关'],['effective','按权益与后台开关解析后的最终状态'],['changes','谁在什么时候改了谁的能力']], operations:'查看目录、查询生效状态、授权/撤销。'},
    audit: {title:'审计日志', description:'记录管理操作时间、动作、目标、结果与非敏感详情。', empty:'暂无审计记录。执行管理操作后会追加记录。', fields:[['at / action','时间与动作'],['target / result','目标与结果'],['detail','JSON 详情，不记录密钥明文']], operations:'查看最近 200 条；不提供篡改或删除。'},
    emailtpl: {title:'邮件模板', description:'覆盖四类邮件的主题与正文；保存前校验占位符，保存后回读比对，变更写入审计。', empty:'模板列表加载失败。', fields:[['subject / body','主题与正文；占位符必须保留'],['variables','每类模板的必需与可选变量'],['source','default 内置 / custom 已覆盖']], operations:'选择模板、编辑保存、用示例变量预览渲染结果。'},
    backup: {title:'备份与容灾', description:'.env 备份键清单 + 全量容灾备份：数据库、站点文件、配置与网关数据每日 03:30 自动打包（保留最近 7 次），可手动触发；产物附 SHA256 校验。', empty:'清单生成失败。', fields:[['key / category','环境变量键与用途分类'],['required / in_file','是否必须备份、是否已写入 .env'],['key_names_sha256','键名集合摘要，用于打包后核对'],['runs / artifacts','备份运行记录与产物大小、SHA256']], operations:'查看清单与缺失项；查看与触发全量备份；不显示、不导出任何密钥值。'},
    deploy: {title:'一键迁移部署', eyebrow:'DEPLOY / OWNER ONLY', description:'把当前站点（应用、前端、配置、网关数据）打包部署到新服务器：先预检目标环境（SSH 连通、OS/内存/磁盘/端口/依赖），再异步执行完整部署并实时跟踪步骤日志。SSH 凭据仅在内存中使用，不落盘、不回显。', empty:'暂无部署任务。', fields:[['预检','SSH 连通 + OS/架构/内存/磁盘/端口占用/python/nginx/mysql/sudo 探测'],['部署','资产打包 tar.gz → SFTP 上传 → 远程落位 → 冒烟验证；单实例锁防并发'],['状态','步骤时间线与结果实时轮询；全程写审计']], operations:'预检目标环境、执行完整部署、查看任务进度。仅 owner 角色可用。'},
    ops: {title:'运维工具集', eyebrow:'OPS / OWNER ONLY', description:'超级智能体运维能力：服务状态总览（systemd/端口/磁盘/内存/负载）、白名单服务日志查看、受控服务重启、手动触发全量备份、MySQL 迁移状态检查。命令白名单执行，不开放任意命令，不暴露任何密钥。', empty:'暂无运维数据。', fields:[['总览','marguerite-site/gateway/nginx 服务状态、关键端口监听、磁盘/内存/负载'],['日志','白名单服务 journalctl 尾部（10-500 行）'],['服务管理','白名单服务 restart/start/stop，需二次确认'],['备份','手动触发全量备份（复用 backup_full.py）'],['迁移状态','当前数据库后端（脱敏）、MySQL 连通、校验日志尾部']], operations:'查看总览与日志、重启白名单服务、触发备份、检查迁移状态。仅 owner 角色可用。'},
    github: {title:'GitHub 集成', eyebrow:'GITHUB APP / OWNER ONLY', description:'GitHub App 配置管理：App 凭据（Client ID/Secret/私钥 AESGCM 加密落库）、webhook 事件日志（HMAC 验签）、安装列表、OAuth 用户授权与设备流代理。错误保留 GitHub 原始码，不翻译。', empty:'暂无 GitHub 数据。', fields:[['配置','App ID/Slug/Client ID/Secret/Webhook Secret/私钥，密钥加密存储不回显'],['Webhook','POST /api/github/webhook，HMAC-SHA256 验签，未配置 secret 时 fail-closed 拒收'],['OAuth 回调','GET /api/github/oauth/callback，code 换 token'],['设备流','POST /api/admin/github/device/code + /device/token，桌面端授权用'],['安装','installation 事件自动维护安装列表']], operations:'保存配置、查看事件日志与安装列表、测试设备流。仅 owner 角色可用。'},
    security: {title:'安防指挥台', eyebrow:'SECURITY / OWNER ONLY', description:'超脑安防可视化：只读聚合 7 张审计表的 24h 态势、管理面拒绝 IP 与动作分布；接通守护子系统的 C-1~C-7 危机运行手册、SOC 规则姿态（默认 log_only、不启用主动响应）与智能体名册。借鉴 AiScan-N 态势感知/登录风险 IP、Active-Defense 恶意 IP 日报、ai_security_guide 模型外授权检查；不执行扫描、不开放任意命令、不回显密钥，动态能力诚实标注未接通。', empty:'暂无安防数据。', fields:[['态势','24h 拒绝数、审计表规模与增量、动作分布、风险 IP Top10'],['运行手册','C-1~C-7 首查三要点、指挥官、升级条件与缓解口径'],['SOC 姿态','log_only/enforce 模式、告警分级、升级分钟数、3-2-1-1-0 备份策略'],['智能体名册','9 名智能体职责与最高风险动作；动态状态未接通'],['能力边界','自动化渗透/欺骗蜜罐/外部 OSINT/主动阻断均未接通']], operations:'刷新只读态势、查看运行手册与 SOC 姿态、查看智能体名册。仅 owner 角色可用。'}
  };

  function toast(message, error=false) {
    const el = $('toast'); el.textContent = message; el.style.background = error ? '#8c342f' : '#0b0f0c'; el.style.borderColor = error ? '#6d2f2b' : '#2a352d'; el.classList.add('show');
    setTimeout(() => el.classList.remove('show'), 3200);
  }
  async function api(path, options={}) {
    const opts = {...options, headers:{...(options.headers||{})}};
    if (options.method && !['GET','HEAD'].includes(options.method.toUpperCase()) && csrf) opts.headers['X-Admin-CSRF'] = csrf;
    if (options.json !== undefined) { opts.headers['Content-Type']='application/json'; opts.body=JSON.stringify(options.json); delete opts.json; }
    // 注意：pathname 会丢掉 ?query——筛选条件必须在请求里可见，所以拼上 search
    const resolved = path.startsWith('/api/') ? new URL(`../${path.slice(1)}`, document.baseURI) : null;
    const requestPath = resolved ? resolved.pathname + resolved.search : path;
    let response;
    try { response = await fetch(requestPath, opts); }
    catch (err) { const netErr = new Error(err?.message || '网络请求失败'); netErr.network = true; throw netErr; }
    const type = response.headers.get('content-type') || '';
    const body = type.includes('json') ? await response.json() : await response.text();
    if (!response.ok) {
      // FastAPI 用 detail：字符串直接展示，数组（字段校验）压成一行，避免只显示 “HTTP 422”
      const raw = body && (body.detail ?? body.error ?? body.message ?? body.code);
      const detail = typeof raw === 'string' ? raw : (raw ? JSON.stringify(raw) : '');
      const err = new Error(detail || `HTTP ${response.status}`);
      err.status = response.status;
      // MCP 错误体为 {code,error}；MCP 视图自行同时展示 code 与服务端 message。
      err.code = body && typeof body === 'object' ? body.code : '';
      err.serverMessage = body && typeof body === 'object' ? (body.error || body.message || '') : '';
      err.detail = detail;
      throw err;
    }
    return body;
  }
  function empty(text, next) { return `<div class="empty" role="status"><span class="empty__icon" aria-hidden="true"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">${ICONS.empty}</svg></span><p>${text}</p>${next ? `<p class="empty__next">下一步：${esc(next)}</p>` : ''}</div>`; }
  function retryButton(id) { return `<button type="button" class="quiet" data-retry="${id}">重试</button>`; }
  function bindRetry(id, handler) {
    const el = document.querySelector(`[data-au-action="${id}"], [data-retry="${id}"]`);
    if (el) el.addEventListener('click', handler);
  }
  const money = (v) => `¥${(Number(v||0)/100).toFixed(2)}`;
  const microsMoney = (v, digits=4) => `¥${(Number(v||0)/1_000_000).toFixed(digits)}`;
  const yuanFromMicros = (v) => String(Number(v||0) / 1_000_000);
  const fmtTokens = (v) => {
    const n = Number(v || 0);
    if (n >= 100_000_000) return `${(n / 100_000_000).toFixed(2)}亿`;
    if (n >= 10_000) return `${(n / 10_000).toFixed(2)}万`;
    return num(n);
  };
  const yuan = (v) => Math.round(Number(v||0)*100);
  const dtToMs = (v) => v ? new Date(v).getTime() : null;
  const msToDt = (v) => { const d=new Date(Number(v)); const p=n=>String(n).padStart(2,'0'); return `${d.getFullYear()}-${p(d.getMonth()+1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`; };
  const ORDER_STATUS = {created:'已创建',pending:'待支付',paid:'已支付',refunded:'已退款',cancelled:'已取消',failed:'异常',anomaly:'异常待处理'};
  const statusPill = (s) => `<span class="pill ${['paid'].includes(s)?'ok':['pending','anomaly','failed'].includes(s)?'warn':'bad'}">${esc(ORDER_STATUS[s]||s)}</span>`;
  const yesNo = (v) => `<span class="pill ${v?'ok':'bad'}">${v?'开启':'关闭'}</span>`;
  const modelStatusPill = (s) => `<span class="pill ${s==='published'?'ok':s==='draft'?'warn':'bad'}">${({published:'已上架',draft:'草稿',hidden:'已隐藏'})[s]||s}</span>`;
  const panelTable = (title, rows, cols, actions, emptyText='暂无记录') => `<div class="panel"><h3>${title}</h3>${rows.length?`<div class="table-wrap" role="region" aria-label="${esc(title)}表格" tabindex="0"><table class="data"><thead><tr>${cols.map(c=>`<th>${c[1]}</th>`).join('')}${actions?'<th>操作</th>':''}</tr></thead><tbody>${rows.map(r=>`<tr>${cols.map(c=>`<td>${typeof c[0]==='function'?c[0](r):esc(r[c[0]] ?? '')}</td>`).join('')}${actions?`<td>${actions(r)}</td>`:''}</tr>`).join('')}</tbody></table></div>`:empty(emptyText)}</div>`;
  function table(rows, columns, actions, emptyText, label) {
    if (!rows.length) return empty(emptyText || views[current].empty, emptyText ? '' : (views[current].operations || ''));
    const head = columns.map(c=>`<th>${c[1]}</th>`).join('') + (actions?'<th>操作</th>':'');
    const body = rows.map(row=>`<tr>${columns.map(c=>`<td>${typeof c[0]==='function'?c[0](row):esc(row[c[0]] ?? '')}</td>`).join('')}${actions?`<td>${actions(row)}</td>`:''}</tr>`).join('');
    return `<div class="table-wrap" role="region" aria-label="${esc(label || views[current]?.title || '数据')}表格" tabindex="0"><table class="data"><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table></div>`;
  }
  function form(id, fields, submitLabel, advancedLabel = '渠道与可选参数') {
    const attrs = (f) => `${f.required?' required':''}${f.minlength?` minlength="${f.minlength}"`:''}${f.min!==undefined?` min="${f.min}"`:''}${f.max!==undefined?` max="${f.max}"`:''}${f.step?` step="${f.step}"`:''}${f.placeholder?` placeholder="${esc(f.placeholder)}"`:''}${f.autocomplete?` autocomplete="${esc(f.autocomplete)}"`:''}${f.spellcheck===false?' spellcheck="false"':''}`;
    const fieldHtml = (f) => `<label class="${f.wide?'wide':''}">${f.label}${f.type==='select'?`<select name="${f.name}">${f.options.map(o=>{const opt=o&&typeof o==='object'?o:{value:o,label:o};const label=opt.label==='true'?'是':opt.label==='false'?'否':opt.label;return `<option value="${esc(opt.value)}" ${f.value!==undefined&&String(f.value)===String(opt.value)?'selected':''}>${esc(label)}</option>`;}).join('')}</select>`:f.type==='textarea'?`<textarea name="${f.name}"${attrs(f)}>${esc(f.value||'')}</textarea>`:`<input name="${f.name}" type="${f.type||'text'}" value="${esc(f.value??'')}"${attrs(f)}>`}${f.hint?`<small class="hint">${esc(f.hint)}</small>`:''}</label>`;
    const primary = fields.filter(f=>!f.advanced);
    const advanced = fields.filter(f=>f.advanced);
    return `<form id="${id}" class="panel"><div class="form-grid">${primary.map(fieldHtml).join('')}</div>`
      + (advanced.length?`<details class="form-advanced"><summary>高级：${advancedLabel}（${advanced.length} 项）</summary><div class="form-grid">${advanced.map(fieldHtml).join('')}</div></details>`:'')
      + `<div class="actions"><button type="submit">${submitLabel}</button></div></form>`;
  }
  function dataOf(formEl) { return Object.fromEntries(new FormData(formEl).entries()); }
  function bind(id, handler) { const el=$(id); if(el) el.addEventListener('submit', async e=>{
    e.preventDefault();
    try {
      const result = await handler(e.target);
      if (result === false) return;
      await render(current);
      toast(typeof result === 'string' && result ? result : '操作成功');
    } catch(err) { toast(UI.errorInfo ? UI.errorInfo(err).title : err.message, true); }
  }); }
  function bindButtons(selector, handler) { document.querySelectorAll(selector).forEach(el=>el.addEventListener('click',()=>handler(el).catch(err=>toast(UI.errorInfo ? UI.errorInfo(err).title : err.message, true)))); }
  function showAdminKey(result) {
    const host = $('admin-key-result');
    if (!host || !result || !result.key_file) return;
    host.textContent = '';
    const box = document.createElement('div');
    box.className = 'au-note au-note--warn';
    const title = document.createElement('b');
    title.textContent = '密钥文件只显示这一次：' + (result.username || '') + ' · ' + (result.key_fingerprint || '');
    const note = document.createElement('p');
    note.textContent = '下载后通过安全渠道交给本人；服务端只保存 PBKDF2 哈希，刷新后无法找回明文。';
    const download = document.createElement('button');
    download.type = 'button';
    download.textContent = '下载 168 位密钥文件';
    download.addEventListener('click', () => {
      const blob = new Blob([result.key_file], {type:'text/plain;charset=utf-8'});
      const url = URL.createObjectURL(blob);
      const a = document.createElement('a');
      a.href = url;
      a.download = 'marguerite-admin-' + (result.username || 'admin') + '.key';
      document.body.appendChild(a);
      a.click();
      a.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1500);
    });
    const copy = document.createElement('button');
    copy.type = 'button';
    copy.className = 'quiet';
    copy.textContent = '复制文件内容';
    copy.addEventListener('click', async () => {
      try { await navigator.clipboard.writeText(result.key_file); toast('密钥文件内容已复制'); }
      catch (_error) { toast('浏览器拒绝剪贴板，请下载文件', true); }
    });
    const actions = document.createElement('div');
    actions.className = 'actions';
    actions.appendChild(download);
    actions.appendChild(copy);
    box.appendChild(title);
    box.appendChild(note);
    box.appendChild(actions);
    host.appendChild(box);
  }
  function renderFields(view) {
    if (!view.fields.length && !view.operations) { $('view-fields').innerHTML = ''; return; }
    $('view-fields').innerHTML = `<details class="panel"><summary>字段表与可用操作</summary><table class="schema"><tbody>${view.fields.map(f=>`<tr><th>${f[0]}</th><td>${f[1]}</td></tr>`).join('')}<tr><th>可用操作</th><td>${view.operations}</td></tr><tr><th>空态文案</th><td>${view.empty}</td></tr></tbody></table></details>`;
  }
  async function render(name) {
    const view = views[name];
    if (!view) return;
    current = name;
    try {
      const url = new URL(location.href);
      if (name === 'overview') url.searchParams.delete('view');
      else url.searchParams.set('view', name);
      history.replaceState(null, '', url.pathname + url.search + url.hash);
    } catch (_err) { /* file:// 或受限环境忽略地址同步 */ }
    document.querySelector('.view-head').hidden = name === 'overview';
    if (name !== 'overview') {
      $('view-title').textContent = view.title;
      $('view-description').textContent = view.description;
      $('view-eyebrow').textContent = view.eyebrow || 'OPERATIONS';
      renderFields(view);
    } else {
      $('view-fields').innerHTML = '';
    }
    $('crumb-current').textContent = view.title;
    document.querySelectorAll('#nav button').forEach(b=>b.classList.toggle('active',b.dataset.view===name));
    // 窄屏侧栏是横向滚动条：把当前项滚到可视区中间，避免“点了看不见在哪”
    const activeNav = document.querySelector('#nav button.active');
    const navBox = $('nav');
    if (activeNav && navBox && navBox.scrollWidth > navBox.clientWidth) {
      const box = navBox.getBoundingClientRect();
      const item = activeNav.getBoundingClientRect();
      if (item.left < box.left || item.right > box.right) {
        navBox.scrollLeft += (item.left - box.left) - (box.width - item.width) / 2;
      }
    }
    $('view-actions').innerHTML='';
    if (name !== 'mcpdev') {
      // 离开 MCP 视图即丢弃内存中的一次性凭据；不清空其他视图正在使用的状态。
      mcpSecretResults = [];
      mcpPolicyNotice = null;
      mcpRequestSeq += 1;
    }
    $('view-content').innerHTML='<div class="panel hint" aria-busy="true">正在读取真实数据…</div>';
    closePalette();
    try { await renderers[name](); }
    catch(err) {
      if (current !== name) return;
      $('view-content').innerHTML = errorCard(err, `retry-${name}`);
      bindRetry(`retry-${name}`, () => render(name));
    }
  }

  /* ------------------------------------------------------------ 概览工具 */
  const DAY_MS = 86_400_000;
  let overviewCache = null;

  const startOfDay = (ms) => { const d = new Date(ms); d.setHours(0, 0, 0, 0); return d.getTime(); };
  const compactMoney = (minor) => {
    const value = Number(minor || 0) / 100;
    const sign = value < 0 ? '-' : '';
    const abs = Math.abs(value);
    if (abs >= 100_000_000) return `${sign}¥${(abs / 100_000_000).toFixed(2)}亿`;
    if (abs >= 10_000) return `${sign}¥${(abs / 10_000).toFixed(2)}万`;
    return `${sign}¥${abs.toFixed(2)}`;
  };
  const compactCount = (value) => {
    const n = Number(value || 0);
    if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
    if (n >= 10_000) return `${(n / 10_000).toFixed(1)}万`;
    if (n >= 1_000) return `${(n / 1_000).toFixed(1)}k`;
    return num(n);
  };
  const shortDate = (ms) => new Date(Number(ms)).toLocaleDateString('zh-CN', { month: '2-digit', day: '2-digit' });
  const shortDateTime = (ms) => new Date(Number(ms)).toLocaleString('zh-CN', { month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit' });

  function dailySeries(orders, days) {
    const today = startOfDay(Date.now());
    const buckets = new Map();
    for (let i = 0; i < days; i += 1) {
      const at = today - (days - 1 - i) * DAY_MS;
      buckets.set(at, { at, revenue: 0, orders: 0 });
    }
    orders.forEach((order) => {
      const created = Number(order.created_at_ms || 0);
      const paidAt = Number(order.paid_at_ms || created);
      const revenueBucket = buckets.get(startOfDay(paidAt));
      const orderBucket = buckets.get(startOfDay(created));
      if (revenueBucket && ['paid', 'refunded'].includes(order.status)) {
        revenueBucket.revenue += Math.max(0, Number(order.amount_minor || 0) - Number(order.refunded_amount_minor || 0));
      }
      if (orderBucket) orderBucket.orders += 1;
    });
    return [...buckets.values()];
  }

  function niceCeil(value) {
    if (!Number.isFinite(value) || value <= 0) return 1;
    const power = 10 ** Math.floor(Math.log10(value));
    const scaled = value / power;
    const step = scaled <= 1 ? 1 : scaled <= 2 ? 2 : scaled <= 5 ? 5 : 10;
    return step * power;
  }

  function sparkline(values) {
    const width = 180;
    const height = 30;
    const max = Math.max(1, ...values.map((v) => Number(v || 0)));
    const points = values.map((value, index) => {
      const x = values.length > 1 ? (index / (values.length - 1)) * width : width / 2;
      const y = height - 2 - (Number(value || 0) / max) * (height - 6);
      return [x, y];
    });
    const path = points.map(([x, y], index) => `${index ? 'L' : 'M'}${x.toFixed(1)} ${y.toFixed(1)}`).join(' ');
    return `<svg viewBox="0 0 ${width} ${height}" preserveAspectRatio="none" aria-hidden="true"><path d="${path}" fill="none" stroke="var(--gold)" stroke-width="1.4" vector-effect="non-scaling-stroke"/></svg>`;
  }

  function lineChart(series, metric) {
    const width = 760;
    const height = 270;
    const pad = { left: 44, right: 12, top: 12, bottom: 28 };
    const innerWidth = width - pad.left - pad.right;
    const innerHeight = height - pad.top - pad.bottom;
    const values = series.map((item) => metric === 'revenue' ? item.revenue : item.orders);
    const max = niceCeil(Math.max(0, ...values));
    const x = (index) => pad.left + (series.length > 1 ? (index / (series.length - 1)) * innerWidth : innerWidth / 2);
    const y = (value) => pad.top + innerHeight - (Number(value || 0) / max) * innerHeight;
    const points = values.map((value, index) => [x(index), y(value)]);
    const line = points.map(([px, py], index) => `${index ? 'L' : 'M'}${px.toFixed(1)} ${py.toFixed(1)}`).join(' ');
    const area = `${line} L ${x(series.length - 1).toFixed(1)} ${(pad.top + innerHeight).toFixed(1)} L ${x(0).toFixed(1)} ${(pad.top + innerHeight).toFixed(1)} Z`;
    const grid = [0, 0.25, 0.5, 0.75, 1].map((ratio) => {
      const gy = pad.top + innerHeight - ratio * innerHeight;
      const label = metric === 'revenue' ? compactMoney(max * ratio) : compactCount(Math.round(max * ratio));
      return `<line x1="${pad.left}" y1="${gy.toFixed(1)}" x2="${width - pad.right}" y2="${gy.toFixed(1)}"/><text class="chart-axis" x="${pad.left - 8}" y="${(gy + 3).toFixed(1)}" text-anchor="end">${esc(label)}</text>`;
    }).join('');
    const labelEvery = series.length <= 7 ? 1 : series.length <= 30 ? 5 : 15;
    const xLabels = series.map((item, index) => {
      if (index % labelEvery !== 0 && index !== series.length - 1) return '';
      return `<text class="chart-axis" x="${x(index).toFixed(1)}" y="${height - 8}" text-anchor="middle">${esc(shortDate(item.at))}</text>`;
    }).join('');
    const dots = series.length <= 31 ? points.map(([px, py], index) => {
      const item = series[index];
      const value = metric === 'revenue' ? compactMoney(item.revenue) : `${num(item.orders)} 笔`;
      return `<circle class="chart-dot" cx="${px.toFixed(1)}" cy="${py.toFixed(1)}" r="2.6"><title>${esc(shortDate(item.at))} · ${esc(value)}</title></circle>`;
    }).join('') : '';
    return `<svg class="chart" viewBox="0 0 ${width} ${height}" role="img" aria-label="${metric === 'revenue' ? '区间成交额趋势' : '区间订单量趋势'}">
      <defs><linearGradient id="revenueArea" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="var(--gold)" stop-opacity="0.22"/><stop offset="1" stop-color="var(--gold)" stop-opacity="0"/></linearGradient></defs>
      <g class="chart-grid">${grid}</g>
      <path class="chart-area" d="${area}"/>
      <path class="chart-line" d="${line}"/>
      ${dots}
      <g>${xLabels}</g>
    </svg>`;
  }

  function kpiCard(options) {
    return `<article class="kpi-card">
      <div class="kpi-card__label">${icon(options.icon)}<span>${esc(options.label)}</span></div>
      <div class="kpi-card__value">${options.value}</div>
      <div class="kpi-card__meta">${options.meta}</div>
      ${options.spark ? `<div class="kpi-card__spark">${options.spark}</div>` : ''}
    </article>`;
  }

  async function renderOverview(force = false) {
    const fresh = overviewCache && Date.now() - overviewCache.at < 60_000;
    if (force || !fresh) {
      const results = await Promise.allSettled([
        api('/api/admin/billing/overview'),
        api('/api/admin/billing/orders?limit=500'),
        api('/api/admin/billing/orgs?limit=12'),
        api('/api/admin/applications'),
        api('/api/stats/summary')
      ]);
      // 首屏概览的网络请求可能比用户点击“模型”更慢；晚到的概览不能覆盖新视图。
      if (current !== 'overview') return;
      if (results.every((result) => result.status === 'rejected')) throw results[0].reason;
      const failed = [];
      const pick = (index, label, fallback) => {
        const result = results[index];
        if (result.status === 'fulfilled') return result.value;
        failed.push(label);
        return fallback;
      };
      overviewCache = {
        billing: pick(0, '商业概览', null),
        orders: pick(1, '订单列表', []),
        orgs: pick(2, '组织列表', []),
        applications: pick(3, '申请队列', []),
        stats: pick(4, '站点统计', null),
        failed,
        at: Date.now()
      };
    }

    const { billing, orders, orgs, applications, stats, failed, at } = overviewCache;
    const counts = billing?.counts || {};
    const moneyData = billing?.money || {};
    const applicationRows = Array.isArray(applications) ? applications : (applications?.items || []);
    const pendingApplications = applicationRows.filter((item) => item.status === 'pending').length;
    const pendingOrders = orders.filter((item) => ['created', 'pending'].includes(item.status)).length;
    const anomalyOrders = orders.filter((item) => ['failed', 'anomaly'].includes(item.status)).length;
    const issues = billing?.reconcile?.issues || [];
    const series = dailySeries(orders, overviewRange);
    const rangeStart = series[0]?.at || startOfDay(Date.now());
    const inRange = orders.filter((item) => Number(item.created_at_ms || 0) >= rangeStart);
    const paidInRange = inRange.filter((item) => ['paid', 'refunded'].includes(item.status));
    const rangeRevenue = paidInRange.reduce((sum, item) => sum + Math.max(0, Number(item.amount_minor || 0) - Number(item.refunded_amount_minor || 0)), 0);
    const averageOrder = paidInRange.length ? rangeRevenue / paidInRange.length : 0;
    const revenueSeries = series.map((item) => item.revenue);
    const hour = new Date().getHours();
    const greeting = hour < 6 ? '凌晨好' : hour < 12 ? '上午好' : hour < 18 ? '下午好' : '晚上好';
    const dateLine = new Date().toLocaleDateString('zh-CN', { year: 'numeric', month: 'long', day: 'numeric', weekday: 'long' });
    const updatedLine = new Date(at).toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' });
    const rangeLabel = `${overviewRange} 天`;
    const chartTitle = overviewMetric === 'revenue' ? '成交额趋势' : '订单量趋势';

    const partial = failed.length
      ? `<div class="panel"><p class="error">部分数据未加载：${failed.map(esc).join('；')}。已加载的数据照常展示，缺失项不以 0 代替。</p></div>`
      : '';

    const recentRows = orders.slice(0, 7).map((order) => `
      <tr>
        <td><span class="order-id" title="${esc(order.id)}">${esc(String(order.id || '').slice(0, 12))}…</span><br><span class="order-org" title="${esc(order.org_id || '')}">${esc(String(order.org_id || '').slice(0, 12))}…</span></td>
        <td><strong>${esc(order.plan_code || '—')}</strong></td>
        <td>${money(order.payable_minor)}</td>
        <td>${statusPill(order.status)}</td>
        <td>${esc(order.provider || '—')}</td>
        <td>${order.created_at_ms ? esc(shortDateTime(order.created_at_ms)) : '—'}</td>
      </tr>`).join('');

    const quickLinks = [
      ['models', '接入与上架模型', '一个表单写渠道、身份与价格'],
      ['usage', '输入/输出成本', '财务对账与成本模型'],
      ['rewards', '星辰与重置卡', '套餐月度赠送、补发与兑付'],
      ['mtusers', '组织与额度', '余额、额度、密钥 RPM'],
      ['orders', '订单与履约', '下单、支付、退款'],
      ['audit', '审计日志', '站点与商业分表']
    ].map(([key, title, note]) => `<button class="quick" type="button" data-goto="${key}">${icon(key)}<span>${esc(title)}<small>${esc(note)}</small></span></button>`).join('');

    $('view-content').innerHTML = `<div class="dash">
      <section class="dash-hero">
        <div class="dash-hero__copy">
          <p class="eyebrow">OPERATIONS / ${esc(rangeLabel)}</p>
          <h2>${greeting}，<em>管理员</em></h2>
          <p>官网、组织、订单与权益在同一条账本上。今天的判断从这里开始。</p>
        </div>
        <div class="dash-hero__side">
          <button id="overview-refresh" class="quiet" type="button">刷新数据</button>
          <p class="dash-hero__date"><b>${esc(dateLine)}</b><span>更新于 ${esc(updatedLine)} · 最近 500 笔订单聚合</span></p>
        </div>
      </section>
      ${partial}
      <section class="kpi-grid">
        ${kpiCard({ icon: 'billing', label: '累计成交', value: `<small>¥</small>${esc(compactMoney(moneyData.gross_paid_minor).replace('¥', ''))}`, meta: `<span>已付 <b>${num(counts.paid_orders || 0)}</b> 笔</span><span>${rangeLabel} ${compactMoney(rangeRevenue)}</span>`, spark: sparkline(revenueSeries) })}
        ${kpiCard({ icon: 'balances', label: '余额负债', value: `<small>¥</small>${esc(compactMoney(moneyData.balance_liability_minor).replace('¥', ''))}`, meta: `<span>累计退款 <b>${compactMoney(moneyData.refunded_minor)}</b></span><span>${issues.length ? `${issues.length} 项差异` : '对账通过'}</span>` })}
        ${kpiCard({ icon: 'users', label: '用户规模', value: `${num(counts.users || 0)}`, meta: `<span>组织 <b>${num(counts.orgs || 0)}</b></span><span>订单 <b>${num(counts.orders || 0)}</b></span>` })}
        ${kpiCard({ icon: 'features', label: '有效权益', value: `${num(counts.active_entitlements || 0)}`, meta: `<span>试用中 <b>${num(counts.active_trials || 0)}</b></span><span>优惠码 <b>${num(counts.coupons || 0)}</b></span>` })}
      </section>
      <section class="dash-grid">
        <article class="card">
          <div class="card__head">
            <div><h3>${chartTitle}</h3><p>${rangeLabel} · 按订单创建与支付时间聚合，金额来自订单原价减退款。</p></div>
            <div class="card__tools">
              <div class="segmented" role="group" aria-label="时间范围">
                ${[7, 30, 90].map((days) => `<button type="button" data-range="${days}" class="${overviewRange === days ? 'active' : ''}">${days}天</button>`).join('')}
              </div>
              <div class="segmented" role="group" aria-label="指标">
                <button type="button" data-metric="revenue" class="${overviewMetric === 'revenue' ? 'active' : ''}">成交额</button>
                <button type="button" data-metric="orders" class="${overviewMetric === 'orders' ? 'active' : ''}">订单量</button>
              </div>
            </div>
          </div>
          <div class="chart-wrap">${lineChart(series, overviewMetric)}</div>
          <div class="chart-summary">
            <span>区间成交<b>${compactMoney(rangeRevenue)}</b></span>
            <span>区间订单<b>${num(inRange.length)}</b></span>
            <span>已付订单<b>${num(paidInRange.length)}</b></span>
            <span>客单价<b>${compactMoney(averageOrder)}</b></span>
          </div>
        </article>
        <div class="dash-side">
          <article class="card">
            <div class="card__head"><div><h3>运行态势</h3><p>实时接口回读，不使用估算值。</p></div></div>
            <div class="status-list">
              <div class="status-row"><div class="status-key"><i class="status-dot ${billing?.reconcile?.ok ? 'ok' : 'bad'}"></i><span>账本对账</span></div><div class="status-value">${billing?.reconcile?.ok ? '通过' : `${issues.length} 项差异`}<small>账户 / 分录 / 配额</small></div></div>
              <div class="status-row"><div class="status-key"><i class="status-dot warn"></i><span>支付渠道</span></div><div class="status-value">${esc(billing?.channel?.mode || '未知')}<small>沙箱，不产生真实扣款</small></div></div>
              <div class="status-row"><div class="status-key"><i class="status-dot ok"></i><span>站点数据</span></div><div class="status-value">${num(stats?.assets_total || 0)} 资产<small>${num(stats?.downloads_total || 0)} 次下载</small></div></div>
              <div class="status-row"><div class="status-key"><i class="status-dot ${(stats?.campaigns_active || 0) > 0 ? 'ok' : ''}"></i><span>进行中活动</span></div><div class="status-value">${num(stats?.campaigns_active || 0)}<small>时间窗口内</small></div></div>
            </div>
            <div class="status-panel__foot"><span>${esc(stats?.source || 'SQLite')} · 直接计数</span><button class="text-link" type="button" data-goto="billing">查看对账 →</button></div>
          </article>
          <article class="card">
            <div class="card__head"><div><h3>待处理</h3><p>需要人做决定的事项。</p></div><span class="pill ${pendingOrders + pendingApplications + anomalyOrders + issues.length ? 'warn' : 'ok'}">${pendingOrders + pendingApplications + anomalyOrders + issues.length ? '有事项' : '清空'}</span></div>
            <div class="todo">
              <button class="todo__item" type="button" data-goto="orders"><span>待支付订单<small>创建或等待渠道回调</small></span><b class="todo__count ${pendingOrders ? 'hot' : ''}">${num(pendingOrders)}</b></button>
              <button class="todo__item" type="button" data-goto="applications"><span>待审申请<small>通过后按档位生成邀请码</small></span><b class="todo__count ${pendingApplications ? 'hot' : ''}">${num(pendingApplications)}</b></button>
              <button class="todo__item" type="button" data-goto="orders"><span>异常订单<small>failed / anomaly</small></span><b class="todo__count ${anomalyOrders ? 'hot' : ''}">${num(anomalyOrders)}</b></button>
              <button class="todo__item" type="button" data-goto="billing"><span>对账差异<small>余额、分录、优惠码、配额</small></span><b class="todo__count ${issues.length ? 'hot' : ''}">${num(issues.length)}</b></button>
            </div>
          </article>
        </div>
      </section>
      <section class="card table-card">
        <div class="card__head"><div><h3>最近订单</h3><p>按创建时间倒序；状态与金额来自订单主表。</p></div><button class="text-link" type="button" data-goto="orders">全部订单 →</button></div>
        ${recentRows ? `<div class="table-wrap"><table class="data"><thead><tr><th>订单 / 组织</th><th>计划</th><th>应付</th><th>状态</th><th>渠道</th><th>创建时间</th></tr></thead><tbody>${recentRows}</tbody></table></div>` : empty('暂无订单。创建组织并下单后，这里会出现真实记录。')}
        <div class="table-card__foot"><span>共 ${num(counts.orders || 0)} 笔订单 · 已付 ${num(counts.paid_orders || 0)} 笔</span><span>最近 ${num(orders.length)} 笔参与聚合</span></div>
      </section>
      <section class="panel">
        <div class="card__head" style="padding:0 0 11px"><div><h3>常用入口</h3><p>直接进入需要处理的分区。</p></div></div>
        <div class="quick-grid">${quickLinks}</div>
      </section>
    </div>`;

    $('#overview-refresh')?.addEventListener('click', () => renderOverview(true).catch((err) => toast(UI.errorInfo ? UI.errorInfo(err).title : err.message, true)));
    document.querySelectorAll('#view-content [data-range]').forEach((button) => button.addEventListener('click', () => {
      overviewRange = Number(button.dataset.range);
      renderOverview(false).catch((err) => toast(err.message, true));
    }));
    document.querySelectorAll('#view-content [data-metric]').forEach((button) => button.addEventListener('click', () => {
      overviewMetric = button.dataset.metric;
      renderOverview(false).catch((err) => toast(err.message, true));
    }));
    document.querySelectorAll('#view-content [data-goto]').forEach((button) => button.addEventListener('click', () => render(button.dataset.goto)));
  }

  /* ------------------------------------------------------------ 官方 MCP 审核 */
  const MCP_SCOPE_OPTIONS = [
    {value:'market.read', label:'行情读取'},
    {value:'account.read', label:'账户读取'},
    {value:'backtest.run', label:'回测运行'},
    {value:'paper.trade', label:'模拟盘交易'}
  ];
  const MCP_STATUS_LABELS = {pending:'待审核', approved:'已批准', rejected:'已拒绝'};

  function mcpTime(value) {
    const n = Number(value);
    return Number.isFinite(n) && n > 0 ? msToDt(n) : '—';
  }
  function mcpHttpUrl(value) {
    try {
      const url = new URL(String(value || ''));
      return ['http:', 'https:'].includes(url.protocol) ? url.href : '';
    } catch (_err) { return ''; }
  }
  function mcpScopeCheckboxes(name, selected) {
    const chosen = new Set(selected || []);
    return `<div class="mcp-scope-grid">${MCP_SCOPE_OPTIONS.map((scope) => `
      <label class="mcp-scope-option"><input type="checkbox" name="${esc(name)}" value="${esc(scope.value)}" ${chosen.has(scope.value) ? 'checked' : ''}>
      <span><b>${esc(scope.value)}</b><small>${esc(scope.label)}</small></span></label>`).join('')}</div>`;
  }
  function mcpStatusPill(status) {
    const cls = status === 'approved' ? 'ok' : status === 'pending' ? 'warn' : 'bad';
    return `<span class="pill ${cls}">${esc(MCP_STATUS_LABELS[status] || status || '未知')}</span>`;
  }
  function mcpSecretCardsHtml() {
    if (!mcpSecretResults.length) return '';
    return `<section class="mcp-secret-stack" aria-label="一次性密钥与领取凭据">${mcpSecretResults.map((item, index) => `
      <article class="au-note au-note--warn mcp-secret-card" data-mcp-secret-index="${index}">
        <div class="mcp-secret-head"><b>一次性凭据 · ${esc(item.email || item.applicationId)}</b>
          <button type="button" class="quiet" data-mcp-secret-close="${index}">关闭并清除</button></div>
        <p><strong>只显示一次，关闭后无法再次查看；邮件会自动发送。</strong>若邮件服务暂时失败，服务端会记录投递失败状态；请先复制并通过安全渠道交给开发者。</p>
        <label>MCP API Key（仅本次响应）<input readonly data-secret-kind="key" data-secret-value value="${esc(item.key)}" autocomplete="off" spellcheck="false"></label>
        <div class="actions"><button type="button" data-mcp-copy="key">复制 API Key</button></div>
        ${item.claimToken ? `<label>Claim token（领取链接凭据，仅本次响应）<textarea readonly rows="2" data-secret-kind="claim" data-secret-value autocomplete="off" spellcheck="false">${esc(item.claimToken)}</textarea></label>
        <div class="actions"><button type="button" class="quiet" data-mcp-copy="claim">复制 claim token</button></div>` : '<p class="hint">服务端未返回 claim token（可能未配置领取加密）；仍可复制上方 Key。</p>'}
        <p class="hint">申请 ID：<span class="code">${esc(item.applicationId)}</span>。刷新或离开本页也会清除此处明文；列表和浏览器本地存储不会保存它。</p>
      </article>`).join('')}</section>`;
  }
  async function mcpCopy(input, button) {
    if (!input) return;
    let copied = false;
    if (navigator.clipboard?.writeText) {
      try { await navigator.clipboard.writeText(input.value); copied = true; }
      catch (_err) { /* 非安全上下文或权限拒绝时走手动选择的兼容复制。 */ }
    }
    if (!copied) {
      try {
        input.focus(); input.select();
        copied = document.execCommand('copy');
      } catch (_err) { copied = false; }
    }
    toast(copied ? '已复制；请通过安全渠道传递' : '浏览器拒绝复制，请手动选择文本', !copied);
  }
  function bindMcpSecretActions() {
    document.querySelectorAll('#view-content [data-mcp-copy]').forEach((button) => {
      button.addEventListener('click', () => {
        const card = button.closest('[data-mcp-secret-index]');
        mcpCopy(card?.querySelector(`[data-secret-kind="${button.dataset.mcpCopy}"]`), button);
      });
    });
    document.querySelectorAll('#view-content [data-mcp-secret-close]').forEach((button) => {
      button.addEventListener('click', () => {
        const index = Number(button.dataset.mcpSecretClose);
        const card = button.closest('[data-mcp-secret-index]');
        card?.querySelectorAll('[data-secret-value]').forEach((input) => { input.value = ''; });
        if (Number.isInteger(index)) mcpSecretResults.splice(index, 1);
        const host = $('mcp-secrets');
        if (host) host.innerHTML = mcpSecretCardsHtml();
        bindMcpSecretActions();
      });
    });
  }
  function mcpFormError(form, err) {
    const node = form?.querySelector('[data-mcp-form-error]');
    if (!node) return;
    node.textContent = mcpErrorText(err);
    node.hidden = false;
  }
  function mcpClearFormError(form) {
    const node = form?.querySelector('[data-mcp-form-error]');
    if (node) { node.textContent = ''; node.hidden = true; }
  }
  async function mcpSubmitButton(form, handler) {
    const button = form?.querySelector('button[type="submit"]');
    mcpClearFormError(form);
    if (button) button.disabled = true;
    try { await handler(); }
    catch (err) { mcpFormError(form, err); }
    finally { if (button) button.disabled = false; }
  }
  function mcpApplicationCard(row) {
    const id = String(row.id || '');
    const flags = Array.isArray(row.risk_flags) ? row.risk_flags : [];
    const website = mcpHttpUrl(row.website_url);
    const activeKeyId = String(row.active_key_id || '');
    const cached = activeKeyId ? mcpPolicyCache.get(activeKeyId) : null;
    const currentScopes = Array.isArray(cached?.scopes) ? cached.scopes : [];
    const rpmKnown = cached && Number.isFinite(Number(cached.rpm));
    const reviewForm = row.status === 'pending' ? `
      <div class="mcp-review-grid">
        <form class="mcp-action-panel" data-mcp-approve-form data-id="${esc(id)}" autocomplete="off">
          <h4>批准并签发活动 Key</h4>
          ${mcpScopeCheckboxes('scopes', ['market.read', 'account.read'])}
          <div class="mcp-form-row">
            <label>RPM（0 表示不限）<input type="number" name="rpm" value="60" min="0" max="10000" step="1" required></label>
            <label>审核原因<input name="reason" value="人工审核通过" maxlength="500" required></label>
          </div>
          <div class="actions"><button type="submit">确认批准并签发</button></div>
          <p class="mcp-inline-error" data-mcp-form-error role="alert" hidden></p>
        </form>
        <form class="mcp-action-panel" data-mcp-reject-form data-id="${esc(id)}" autocomplete="off">
          <h4>拒绝申请</h4>
          <label>拒绝原因（必填，写入审计）<textarea name="reason" maxlength="500" required placeholder="说明资料或用途未通过审核的原因"></textarea></label>
          <div class="actions"><button type="submit" class="danger">确认拒绝</button></div>
          <p class="mcp-inline-error" data-mcp-form-error role="alert" hidden></p>
        </form>
      </div>` : '';
    const policyForm = row.status === 'approved' && activeKeyId ? `
      <form class="mcp-action-panel mcp-policy-form" data-mcp-policy-form data-id="${esc(id)}" data-key-id="${esc(activeKeyId)}" autocomplete="off">
        <h4>调整活动 Key 权限与 RPM</h4>
        <p class="hint">当前 scopes：${cached ? currentScopes.map((scope) => `<span class="tag">${esc(scope)}</span>`).join(' ') || '空' : '申请列表未返回；不勾选“重设 scopes”则保持不变'}<br>
          当前 RPM：${rpmKnown ? esc(cached.rpm) : '未知（留空则保持不变）'}。Key ID：<span class="code">${esc(activeKeyId)}</span></p>
        <label class="mcp-check-line"><input type="checkbox" name="replace_scopes" value="1"> 重设 scopes（勾选后以下选择才会提交；全部不选即清空权限）</label>
        <fieldset class="mcp-scope-fieldset">${mcpScopeCheckboxes('policy_scopes', currentScopes)}</fieldset>
        <div class="mcp-form-row">
          <label>新 RPM（留空保持不变；0 表示不限）<input type="number" name="rpm" min="0" max="10000" step="1" placeholder="${rpmKnown ? esc(cached.rpm) : '保持当前值'}"></label>
          <label>调整原因<input name="reason" value="管理员调整 MCP Key 策略" maxlength="500"></label>
        </div>
        <div class="actions"><button type="submit">保存 Key 策略</button></div>
        <p class="mcp-inline-error" data-mcp-form-error role="alert" hidden></p>
      </form>` : (row.status === 'approved' ? '<div class="au-note"><b>当前没有活动 Key</b><span>active_key_id 为空（可能已吊销），本页不猜测 Key ID，也不调用普通用户的 Key 列表。需要时由申请人重新签发。</span></div>' : '');
    return `<article class="panel mcp-app-card" data-mcp-app-id="${esc(id)}">
      <header class="mcp-app-head">
        <div><h3>${esc(row.email || '未提供邮箱')}</h3><p class="code">${esc(id)} · user ${esc(row.user_id || '—')}</p></div>
        <div class="mcp-pills">${mcpStatusPill(row.status)}<span class="pill ${row.risk_level === 'high' ? 'bad' : 'ok'}">风险：${esc(row.risk_level || 'unknown')}</span></div>
      </header>
      <dl class="mcp-meta">
        <div><dt>提交时间</dt><dd>${mcpTime(row.created_at_ms)}</dd></div>
        <div><dt>审核时间</dt><dd>${mcpTime(row.reviewed_at_ms)}</dd></div>
        <div><dt>签发次数</dt><dd>${num(row.issued_count || 0)}</dd></div>
        <div><dt>活动 Key</dt><dd><span class="code">${esc(activeKeyId || '—')}</span></dd></div>
      </dl>
      <div class="mcp-text-grid">
        <section><h4>用途</h4><p class="mcp-prewrap">${esc(row.purpose || '—')}</p></section>
        <section><h4>场景</h4><p class="mcp-prewrap">${esc(row.scene || '—')}</p></section>
      </div>
      <p class="mcp-website"><b>网站：</b>${website ? `<a href="${esc(website)}" target="_blank" rel="noopener noreferrer">${esc(row.website_url)}</a>` : `<span class="hint">${esc(row.website_url || '未填写或不是合法 http(s) 地址')}</span>`}</p>
      <div class="mcp-risk"><b>风险标记：</b>${flags.length ? flags.map((flag) => `<span class="tag bad">${esc(flag)}</span>`).join(' ') : '<span class="tag ok">未命中高风险关键词</span>'}</div>
      <p class="mcp-review-reason"><b>审核备注：</b><span class="mcp-prewrap">${esc(row.review_reason || '—')}</span></p>
      ${reviewForm}
      ${policyForm}
    </article>`;
  }
  function bindMcpApplicationForms() {
    document.querySelectorAll('#view-content [data-mcp-approve-form]').forEach((form) => {
      form.addEventListener('submit', (event) => {
        event.preventDefault();
        mcpSubmitButton(form, async () => {
          const data = new FormData(form);
          const scopes = data.getAll('scopes').map(String);
          const rpmRaw = String(data.get('rpm') || '').trim();
          const rpm = Number(rpmRaw);
          if (!/^\d+$/.test(rpmRaw) || rpm < 0 || rpm > 10000) throw new Error('RPM 必须是 0–10000 的整数');
          const result = await api(`/api/mcp/v1/admin/applications/${encodeURIComponent(form.dataset.id)}/approve`, {
            method:'POST', json:{reason:String(data.get('reason') || 'manual_review_passed'), scopes, rpm}
          });
          if (result.key_info?.id) mcpPolicyCache.set(String(result.key_info.id), result.key_info);
          if (result.created === true && result.key) {
            mcpSecretResults.push({
              applicationId:result.application?.id || form.dataset.id,
              email:result.application?.email || mcpRows.find((row) => String(row.id) === form.dataset.id)?.email || '',
              key:result.key,
              claimToken:result.claim?.token || '',
            });
            toast('已批准并签发新 Key；一次性凭据已显示在页面上方');
          } else if (result.created === true) {
            mcpPolicyNotice = {tone:'warn', text:'批准请求已成功，但响应缺少一次性 Key。请刷新核对 active_key_id；不要假定明文仍可找回。'};
            toast('批准已写入，但响应缺少 Key，请查看页内提示', true);
          } else {
            mcpPolicyNotice = {tone:'info', text:'该申请已有活动 Key：created=false、key=null，未重复签发，也不是操作失败。可在“已批准”筛选中调整现有 Key 策略。'};
            toast('已有活动 Key，未重复签发');
          }
          await loadMcpApplications();
        });
      });
    });
    document.querySelectorAll('#view-content [data-mcp-reject-form]').forEach((form) => {
      form.addEventListener('submit', (event) => {
        event.preventDefault();
        mcpSubmitButton(form, async () => {
          const data = new FormData(form);
          const reason = String(data.get('reason') || '').trim();
          if (!reason) throw new Error('拒绝原因不能为空');
          await api(`/api/mcp/v1/admin/applications/${encodeURIComponent(form.dataset.id)}/reject`, {
            method:'POST', json:{reason}
          });
          mcpPolicyNotice = {tone:'info', text:`已拒绝申请 ${form.dataset.id}；原因已写入审核记录。`};
          toast('申请已拒绝');
          await loadMcpApplications();
        });
      });
    });
    document.querySelectorAll('#view-content [data-mcp-policy-form]').forEach((form) => {
      const replace = form.querySelector('input[name="replace_scopes"]');
      const fieldset = form.querySelector('.mcp-scope-fieldset');
      const sync = () => { if (fieldset) fieldset.disabled = !replace.checked; };
      replace?.addEventListener('change', sync);
      sync();
      form.addEventListener('submit', (event) => {
        event.preventDefault();
        mcpSubmitButton(form, async () => {
          const data = new FormData(form);
          const rpmRaw = String(data.get('rpm') || '').trim();
          const replaceScopes = replace?.checked === true;
          if (!replaceScopes && rpmRaw === '') throw new Error('没有需要保存的变更：请勾选重设 scopes 或填写新 RPM');
          const payload = {reason:String(data.get('reason') || 'admin_policy_update')};
          if (replaceScopes) payload.scopes = data.getAll('policy_scopes').map(String);
          if (rpmRaw !== '') {
            if (!/^\d+$/.test(rpmRaw)) throw new Error('RPM 必须是 0–10000 的整数，或留空保持不变');
            const rpm = Number(rpmRaw);
            if (rpm > 10000) throw new Error('RPM 不能超过 10000；0 表示不限');
            payload.rpm = rpm;
          }
          const result = await api(`/api/mcp/v1/admin/keys/${encodeURIComponent(form.dataset.keyId)}/policy`, {method:'POST', json:payload});
          const keyView = result?.key?.id ? result.key : result;
          if (!keyView?.id) throw new Error('策略接口未返回 Key view；请刷新核对，勿将请求视为已确认');
          mcpPolicyCache.set(String(keyView.id), keyView);
          mcpPolicyNotice = {tone:'ok', text:`Key ${keyView.id} 策略已回读确认：scopes=${(keyView.scopes || []).join(',') || '空'}；RPM=${keyView.rpm}。`};
          toast('Key 策略已保存并回读确认');
          await loadMcpApplications();
        });
      });
    });
  }
  function paintMcpApplications() {
    if (current !== 'mcpdev') return;
    const host = $('view-content');
    if (!host) return;
    const notice = mcpPolicyNotice ? `<div class="au-note au-note--${mcpPolicyNotice.tone === 'warn' ? 'warn' : 'tip'}" role="status"><span>${esc(mcpPolicyNotice.text)}</span></div>` : '';
    const emptyText = mcpStatus ? `当前没有“${MCP_STATUS_LABELS[mcpStatus] || mcpStatus}”状态的申请。可切换状态或刷新；新申请提交后会出现在这里。` : '目前没有任何 MCP 开发者申请。';
    host.innerHTML = `${notice}<div id="mcp-secrets">${mcpSecretCardsHtml()}</div>` +
      (mcpRows.length ? `<div class="mcp-app-list">${mcpRows.map(mcpApplicationCard).join('')}</div>` : stateCard({kind:'empty', title:'没有匹配的 MCP 申请', hint:emptyText}));
    bindMcpSecretActions();
    bindMcpApplicationForms();
  }
  async function loadMcpApplications() {
    const seq = ++mcpRequestSeq;
    try {
      const query = new URLSearchParams({limit:'100', offset:'0'});
      if (mcpStatus) query.set('status', mcpStatus);
      const data = await api(`/api/mcp/v1/admin/applications?${query.toString()}`);
      if (seq !== mcpRequestSeq || current !== 'mcpdev') return;
      if (!Array.isArray(data?.applications)) throw new Error('响应缺少 applications 数组，无法确认列表契约');
      mcpRows = data.applications;
      paintMcpApplications();
    } catch (err) {
      if (seq !== mcpRequestSeq || current !== 'mcpdev') return;
      mcpRows = [];
      $('view-content').innerHTML = `<div id="mcp-secrets">${mcpSecretCardsHtml()}</div>${mcpErrorCard(err, 'retry-mcpdev')}`;
      bindMcpSecretActions();
      document.querySelector('[data-au-action="retry-mcpdev"], [data-retry="retry-mcpdev"]')?.addEventListener('click', () => render('mcpdev'));
    }
  }

  const renderers = {
    async guide() {
      $('view-actions').innerHTML = `<div class="au-action-wide"><div class="au-note au-note--tip"><b>先记住这条路径</b><span>接入模型 → 检查价格 → 上架 → 在套餐里配置每月星辰/重置卡 → 财务看输入/输出成本。日常不需要进入网关或商业化运营台。</span></div></div>`;
      $('view-content').innerHTML = `
        <section class="au-steps">
          <article class="au-step"><span class="au-step__index">01</span><h3>接入并上架模型</h3><p>一个表单同时创建上游渠道和对外模型身份。上游名只给管理员看，对外只出现 public_id。</p><button type="button" data-goto="models">去接入模型</button></article>
          <article class="au-step"><span class="au-step__index">02</span><h3>配置套餐权益</h3><p>设置每个套餐每月赠送多少星辰、几张重置卡；支付成功后自动进入组织账本。</p><button type="button" data-goto="rewards">去配置星辰</button></article>
          <article class="au-step"><span class="au-step__index">03</span><h3>看成本与对账</h3><p>输入、缓存、输出、推理 token 分开统计，实际结算与估算差额单独列出。</p><button type="button" data-goto="usage">去看成本</button></article>
        </section>
        <div class="au-note-grid">
          <article class="au-note"><b>找不到功能时</b><span>左侧“模型与商业”是日常主路径；用户授权、订单、套餐都在同一组。旧网关与商业化地址会自动跳回这里，不再维护第二套页面。</span></article>
          <article class="au-note"><b>上架不是保存</b><span>保存草稿不会出现在对外目录；必须点击“上架”，且模型要有启用的上游渠道。</span></article>
          <article class="au-note"><b>金额单位</b><span>页面输入“元/百万 token”，后端保存整数微单位；订单金额以分存储，展示以元。</span></article>
        </div>
        <section class="panel">
          <h3>管理员路径对照</h3>
          <div class="au-path-grid">
            <div><span>接入与上架</span><b>模型接入与上架</b><small>渠道、身份、价格、发布</small></div>
            <div><span>套餐与积分</span><b>星辰与重置卡</b><small>月度赠送、补发、兑付</small></div>
            <div><span>财务成本</span><b>成本与用量</b><small>输入/输出拆分与 CSV</small></div>
            <div><span>用户与额度</span><b>用户与组织</b><small>余额、额度、RPM</small></div>
            <div><span>订单履约</span><b>订单与履约</b><small>下单、支付、退款</small></div>
            <div><span>高级排障</span><b>网关排障 / 商业化运营台</b><small>顶部互链，日常无需进入</small></div>
          </div>
        </section>`;
      document.querySelectorAll('#view-content [data-goto]').forEach((button) => button.addEventListener('click', () => render(button.dataset.goto)));
    },
    async models() {
      const flow = await api('/api/admin/model-flow');
      const kinds = (flow.channel_kinds || []).map((item) => item.kind);
      const kindLabels = { openai_self_hosted: 'OpenAI 兼容（自建/中转）', openai_byok: 'BYOK 自带密钥', openai_licensed: '企业授权渠道' };
      const kindOptions = kinds.length ? kinds.map((kind) => ({ value: kind, label: kindLabels[kind] || kind.replaceAll('_', ' ') })) : [{ value: 'openai_self_hosted', label: 'OpenAI 兼容（自建/中转）' }];
      const credentialOptions = [
        { value: 'vault', label: '后台加密保存（推荐）' },
        { value: 'env', label: '服务器环境变量（运维预配置）' },
        { value: 'none', label: '无需凭据' }
      ];
      const summary = flow.summary || {};
      const editingModel = editingModelId ? (flow.catalog || []).find((row) => row.id === editingModelId) : null;
      if (editingModelId && !editingModel) editingModelId = '';
      const editingChannel = editingChannelId ? (flow.channels || []).find((row) => row.id === editingChannelId) : null;
      if (editingChannelId && !editingChannel) editingChannelId = '';
      const modelEditor = editingModel ? form('model-edit-form', [
        {name:'display_name', label:'展示名称', required:true, value:editingModel.display_name},
        {name:'version', label:'对外版本', required:true, value:editingModel.version},
        {name:'release_stage', label:'发布阶段', type:'select', options:[{value:'preview',label:'预览'},{value:'ga',label:'正式可用'},{value:'stable',label:'稳定'},{value:'deprecated',label:'已弃用'},{value:'retired',label:'已下线'}], value:editingModel.release_stage},
        {name:'context_window', label:'上下文窗口', type:'number', min:1024, value:String(editingModel.context_window)},
        {name:'max_output', label:'最大输出', type:'number', min:128, value:String(editingModel.max_output)},
        {name:'input_micros_per_mtok', label:'输入价（元/百万 token）', type:'number', step:'0.01', min:0, value:yuanFromMicros(editingModel.pricing?.input_micros_per_mtok)},
        {name:'output_micros_per_mtok', label:'输出价（元/百万 token）', type:'number', step:'0.01', min:0, value:yuanFromMicros(editingModel.pricing?.output_micros_per_mtok)},
        {name:'cached_input_micros_per_mtok', label:'缓存命中价（元/百万 token）', type:'number', step:'0.01', min:0, value:yuanFromMicros(editingModel.pricing?.cached_input_micros_per_mtok), advanced:true},
        {name:'capabilities', label:'能力（逗号分隔）', value:(editingModel.capabilities || []).join(','), advanced:true},
        {name:'sort_order', label:'排序值', type:'number', min:0, value:String(editingModel.sort_order ?? 500), advanced:true},
        {name:'summary', label:'对外简介', type:'textarea', wide:true, value:editingModel.summary || ''}
      ], '保存模型修改') + `<div class="actions"><button type="button" class="quiet" id="cancel-model-edit">取消编辑</button></div>` : '';
      const channelEditor = editingChannel ? form('channel-edit-form', [
        {name:'name', label:'渠道名称', required:true, value:editingChannel.name},
        {name:'provider', label:'上游提供方', required:true, value:editingChannel.provider},
        {name:'base_url', label:'上游地址', required:true, value:editingChannel.base_url},
        {name:'priority', label:'优先级', type:'number', min:0, value:String(editingChannel.priority ?? 100)},
        {name:'weight', label:'权重', type:'number', min:1, value:String(editingChannel.weight ?? 1)},
        {name:'authorization_ref', label:'授权凭据编号（仅 licensed）', value:editingChannel.authorization_ref || '', advanced:true},
        {name:'enabled', label:'渠道状态', type:'select', options:[{value:'true',label:'启用'},{value:'false',label:'停用'}], value:editingChannel.enabled ? 'true' : 'false'}
      ], '保存渠道设置') + `<div class="actions"><button type="button" class="quiet" id="cancel-channel-edit">取消编辑</button></div>` : '';
      $('view-actions').innerHTML = `<div class="au-action-wide"><div class="au-note au-note--tip"><b>一个表单，两个事实</b><span>保存时会同时写“上游渠道”和“对外模型目录”。选择“是，保存并上架”后才进入官网模型列表；未接渠道的草稿不能上架。</span></div>`
        + form('model-flow-form', [
          {name:'public_id', label:'对外模型 ID（public_id）', required:true, placeholder:'marguerite-chat-pro', hint:'小写字母/数字/点/下划线/连字符；对外只出现这个名称'},
          {name:'display_name', label:'展示名称', required:true, placeholder:'Marguerite M Pro'},
          {name:'version', label:'对外版本', required:true, placeholder:'2026.11', hint:'对外身份的一部分，不能留空'},
          {name:'upstream_model', label:'上游模型名（仅管理员可见）', required:true, placeholder:'upstream-model-v1'},
          {name:'provider', label:'上游提供方', required:true, placeholder:'your-provider'},
          {name:'base_url', label:'上游地址', required:true, placeholder:'https://upstream.example/v1', hint:'填写真实上游地址；留空无法保存'},
          {name:'channel_name', label:'渠道名称（可空）', placeholder:'主渠道 / 备用渠道', advanced:true},
          {name:'channel_kind', label:'渠道类型', type:'select', options:kindOptions, value:'openai_self_hosted', advanced:true},
          {name:'credential_kind', label:'凭据方式', type:'select', options:credentialOptions, value:'vault', hint:'后台加密保存只写不读；环境变量需运维预先配置'},
          {name:'credential_secret', label:'上游 API Key（只写不读）', type:'password', placeholder:'sk-...', autocomplete:'new-password', spellcheck:false, hint:'保存后数据库只存密文，不会回显；选“环境变量”时留空'},
          {name:'credential_ref', label:'环境变量名（仅 env）', placeholder:'UPSTREAM_API_KEY', hint:'只保存变量名；密钥由服务器进程环境提供', advanced:true},
          {name:'authorization_ref', label:'授权凭据编号（仅 licensed）', placeholder:'合同号 / 授权书编号', advanced:true},
          {name:'input_micros_per_mtok', label:'输入价（元/百万 token）', type:'number', step:'0.01', min:0, value:'0', hint:'按上游成本价填写；0 表示免费'},
          {name:'output_micros_per_mtok', label:'输出价（元/百万 token）', type:'number', step:'0.01', min:0, value:'0', hint:'用于财务拆分输入/输出成本'},
          {name:'cached_input_micros_per_mtok', label:'缓存命中价（元/百万 token）', type:'number', step:'0.01', min:0, value:'0', advanced:true},
          {name:'context_window', label:'上下文窗口', type:'number', min:1024, value:'32768'},
          {name:'max_output', label:'最大输出', type:'number', min:128, value:'4096'},
          {name:'capabilities', label:'能力（逗号分隔）', value:'stream,tools', hint:'可选：stream、tools、json、vision、reasoning', advanced:true},
          {name:'release_stage', label:'发布阶段', type:'select', options:[{value:'preview',label:'预览'},{value:'ga',label:'正式可用'},{value:'stable',label:'稳定'},{value:'deprecated',label:'已弃用'},{value:'retired',label:'已下线'}], advanced:true},
          {name:'summary', label:'对外简介', type:'textarea', wide:true, placeholder:'一句话说明适合什么任务；公开目录会展示'},
          {name:'publish', label:'保存后立即上架', type:'select', options:[{value:'false',label:'否，先存草稿'},{value:'true',label:'是，保存并上架'}], value:'false'}
        ], '保存模型') + `<div class="actions"><button type="button" id="probe-model-flow" class="quiet">测试连接</button><span id="probe-result" class="hint" role="status"></span><button type="button" id="sync-model-flow" class="quiet">扫描渠道，生成缺失草稿</button><span class="hint">用于把老渠道里的模型补进目录，不覆盖已编辑文案。</span></div></div>`;
      $('view-content').innerHTML = `<div class="stats">${[['channels','渠道'],['enabled_channels','启用渠道'],['catalog','目录模型'],['published','已上架'],['drafts','草稿'],['routable','可路由']].map(([key,label])=>`<div class="stat"><b class="au-num">${num(summary[key]||0)}</b>${label}</div>`).join('')}</div>`
        + (editingModel ? `<div class="au-note au-note--tip"><b>正在编辑模型 ${esc(editingModel.id)}</b><span>只改对外目录的展示、能力与价格，不改上游路由和密钥；保存后立即影响官网模型卡。</span></div>` + modelEditor : '')
        + (editingChannel ? `<div class="au-note au-note--tip"><b>正在编辑渠道 ${esc(editingChannel.name)}</b><span>这里只改渠道名称、上游地址、优先级与启停；密钥在下方单独补录/轮换。</span></div>` + channelEditor : '')
        + (!flow.vault_ready ? `<div class="au-note au-note--warn"><b>密钥库未启用</b><span>服务器尚未配置 GW_SECRET_KEY，无法加密保存 API Key。可以让运维配置后重启，或改用服务器环境变量方式。</span></div>` : '')
        + (flow.routed_without_catalog?.length ? `<div class="au-note au-note--warn"><b>有路由但没有对外身份</b><span>${flow.routed_without_catalog.map(esc).join('、')} 已在渠道里，但模型目录没有对应记录。点击“生成缺失草稿”后补价格再上架。</span></div>` : '')
        + (() => {
          const stuck = (flow.catalog || []).filter(r => r.status === 'published' && !r.routable);
          return stuck.length ? `<div class="au-note au-note--warn"><b>${num(stuck.length)} 个已上架模型没有可路由渠道</b><span>${stuck.map(r=>esc(r.display_name)).join('、')} 在对外目录里是“已上架”，但没有启用的上游渠道，前台与网关调用会失败。先新建并启用渠道，再重新上架；或先下架这些模型。</span></div>` : '';
        })()
        + panelTable('对外模型目录', flow.catalog, [
          [r=>`<b>${esc(r.display_name)}</b><br><span class="code">${esc(r.id)}</span>`,'模型'],
          [r=>esc(r.version),'对外版本'],
          [r=>esc((r.channel_names||[]).join('、')||'—'),'渠道'],
          [r=>`${modelStatusPill(r.status)} ${r.routable?'<span class="pill ok">可路由</span>':'<span class="pill bad">未接渠道</span>'}`,'状态'],
          [r=>`${microsMoney(r.pricing.input_micros_per_mtok)} / ${microsMoney(r.pricing.output_micros_per_mtok)}`,'输入 / 输出价'],
          [r=>`${fmtTokens(r.context_window)} / ${fmtTokens(r.max_output)}`,'上下文 / 输出']
        ], r=>`${r.status==='published'?`<button class="quiet" data-hide-model="${esc(r.id)}">下架</button>`:`<button data-publish-model="${esc(r.id)}" ${r.routable?'':'disabled title="先接入或启用渠道"'}>上架</button>`} <button class="quiet" data-edit-model="${esc(r.id)}">编辑</button> <button class="quiet" data-usage-model="${esc(r.id)}">看成本</button>`, '还没有模型。用上方表单接入第一个模型。', '对外模型目录')
        + panelTable('上游渠道（仅管理员可见）', flow.channels, [
          [r=>`<b>${esc(r.name)}</b><br><span class="code">${esc(r.id)}</span>`,'渠道'],
          [r=>`${esc(r.provider)}<br><span class="hint">${esc(r.kind)}</span>`,'提供方 / 类型'],
          [r=>`<span class="code">${esc(r.base_url)}</span>`,'地址'],
          [r=>`${esc(r.credential_kind)}${r.has_secret?' · <span class="pill ok">密文已保存</span>':''}${r.credential_ref?` · <span class="code">${esc(r.credential_ref)}</span>`:''}`,'凭据'],
          [r=>(r.models||[]).map(m=>`<span class="code">${esc(m.public_id)}</span> → ${esc(m.upstream_model)}`).join('<br>')||'—','路由'],
          [r=>`${r.enabled?'<span class="pill ok">启用</span>':'<span class="pill bad">停用</span>'} <span class="hint">${esc(r.health_label)}</span>`,'状态']
        ], r=>`<button class="quiet" data-edit-channel="${esc(r.id)}">编辑</button> <button class="quiet" data-probe-channel="${esc(r.id)}">探测</button>`, '还没有上游渠道。', '上游渠道')
        + (flow.channels.length ? form('channel-credential-form', [
          {name:'channel_id', label:'渠道', type:'select', options:flow.channels.map(c=>({value:c.id,label:`${c.name}（${c.credential_kind}${c.has_secret?'，已存密钥':''}）`}))},
          {name:'credential_kind', label:'新的凭据方式', type:'select', options:credentialOptions, value:'vault'},
          {name:'credential_secret', label:'新 API Key（留空则保留旧密钥）', type:'password', placeholder:'sk-...', autocomplete:'new-password', spellcheck:false},
          {name:'credential_ref', label:'环境变量名（仅 env）', placeholder:'UPSTREAM_API_KEY', advanced:true}
        ], '更新渠道密钥') : '')
        + `<div class="au-note"><b>身份披露边界</b><span>这里记录的是真实上游 provider/model，只用于管理员排障与审计。对外目录、模型列表、响应头与错误体只出现 Marguerite 的 public_id 与品牌身份；匿名化不改变模型能力、推理深度或工具调用。</span></div>`;
      bind('model-flow-form', async (f) => {
        const d = dataOf(f);
        const payload = {
          ...d,
          context_window: Number(d.context_window), max_output: Number(d.max_output),
          input_micros_per_mtok: Math.round(Number(d.input_micros_per_mtok || 0) * 1_000_000),
          output_micros_per_mtok: Math.round(Number(d.output_micros_per_mtok || 0) * 1_000_000),
          cached_input_micros_per_mtok: Math.round(Number(d.cached_input_micros_per_mtok || 0) * 1_000_000),
          capabilities: d.capabilities.split(',').map((item)=>item.trim()).filter(Boolean),
          publish: d.publish === 'true'
        };
        const secret = String(d.credential_secret || '').trim();
        if (secret) payload.credential_secret = secret;
        else delete payload.credential_secret;
        const result = await api('/api/admin/model-flow', {method:'POST', json:payload});
        return result.message || '模型已保存';
      });
      bind('model-edit-form', async (f) => {
        const d = dataOf(f);
        const payload = {
          display_name: d.display_name,
          version: d.version,
          release_stage: d.release_stage,
          context_window: Number(d.context_window),
          max_output: Number(d.max_output),
          capabilities: d.capabilities.split(',').map((item)=>item.trim()).filter(Boolean),
          summary: d.summary,
          sort_order: Number(d.sort_order || 0),
          pricing: {
            input_micros_per_mtok: Math.round(Number(d.input_micros_per_mtok || 0) * 1_000_000),
            output_micros_per_mtok: Math.round(Number(d.output_micros_per_mtok || 0) * 1_000_000),
            cached_input_micros_per_mtok: Math.round(Number(d.cached_input_micros_per_mtok || 0) * 1_000_000)
          }
        };
        const result = await api(`/api/commerce/admin/models/${encodeURIComponent(editingModelId)}`, {method:'PUT', json:payload});
        editingModelId = '';
        return result.message || '模型已更新';
      });
      $('cancel-model-edit')?.addEventListener('click', async () => { editingModelId = ''; await render('models'); });
      bind('channel-edit-form', async (f) => {
        const d = dataOf(f);
        const payload = {
          name: d.name,
          provider: d.provider,
          base_url: d.base_url,
          priority: Number(d.priority),
          weight: Number(d.weight),
          authorization_ref: d.authorization_ref,
          enabled: d.enabled === 'true'
        };
        const result = await api(`/api/gateway/admin/channels/${encodeURIComponent(editingChannelId)}`, {method:'PUT', json:payload});
        editingChannelId = '';
        return result.message || '渠道设置已保存';
      });
      $('cancel-channel-edit')?.addEventListener('click', async () => { editingChannelId = ''; await render('models'); });
      bind('channel-credential-form', async (f) => {
        const d = dataOf(f);
        const payload = {credential_kind: d.credential_kind, credential_ref: d.credential_ref};
        const secret = String(d.credential_secret || '').trim();
        if (secret) payload.credential_secret = secret;
        const result = await api(`/api/admin/model-flow/channels/${encodeURIComponent(d.channel_id)}/credential`, {method:'POST', json:payload});
        return result.message || '渠道密钥已更新';
      });
      $('probe-model-flow')?.addEventListener('click', async () => {
        const formEl = $('model-flow-form');
        const out = $('probe-result');
        if (!formEl) return;
        const d = dataOf(formEl);
        const payload = {
          provider: d.provider, base_url: d.base_url, channel_kind: d.channel_kind,
          credential_kind: d.credential_kind, credential_ref: d.credential_ref,
          authorization_ref: d.authorization_ref
        };
        const secret = String(d.credential_secret || '').trim();
        if (secret) payload.credential_secret = secret;
        const button = $('probe-model-flow');
        button.disabled = true;
        if (out) out.textContent = '探测中……';
        try {
          const result = await api('/api/admin/model-flow/probe', {method:'POST', json:payload});
          const mark = result.ok === true ? '✓ ' : result.ok === false ? '× ' : 'ℹ ';
          if (out) out.textContent = mark + (result.message || '探测完成');
          toast(result.ok === true ? '连接测试通过' : (result.message || '连接测试未通过'));
        } catch (error) {
          if (out) out.textContent = '× ' + error.message;
          toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true);
        } finally {
          button.disabled = false;
        }
      });
      $('sync-model-flow')?.addEventListener('click', async () => {
        try { const result = await api('/api/admin/model-flow/sync', {method:'POST'}); toast(result.message || '已扫描'); await render('models'); }
        catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      });
      bindButtons('[data-edit-model]', async (el) => {
        editingChannelId = '';
        editingModelId = el.dataset.editModel;
        await render('models');
      });
      bindButtons('[data-edit-channel]', async (el) => {
        editingModelId = '';
        editingChannelId = el.dataset.editChannel;
        await render('models');
      });
      bindButtons('[data-publish-model]', async (el) => {
        try { const result = await api(`/api/admin/model-flow/${encodeURIComponent(el.dataset.publishModel)}/publish`, {method:'POST'}); toast(result.message || '已上架'); await render('models'); }
        catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      });
      bindButtons('[data-hide-model]', async (el) => {
        if (!confirm('下架后官网模型列表立即隐藏，但历史用量与订单不动。继续？')) return;
        try { await api(`/api/commerce/admin/models/${encodeURIComponent(el.dataset.hideModel)}/status`, {method:'POST', json:{status:'hidden'}}); toast('已下架'); await render('models'); }
        catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      });
      bindButtons('[data-probe-channel]', async (el) => {
        el.disabled = true;
        try { const result = await api(`/api/gateway/admin/channels/${encodeURIComponent(el.dataset.probeChannel)}/probe`, {method:'POST'}); toast(result.health?.ok ? '渠道探测正常' : (result.health?.detail || '渠道探测失败')); await render('models'); }
        catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); el.disabled = false; }
      });
      bindButtons('[data-usage-model]', async (el) => { usageDays = 30; usageOrg = ''; await render('usage'); });
    },
    async usage() {
      const query = new URLSearchParams({days:String(usageDays)});
      if (usageOrg) query.set('org_id', usageOrg);
      const data = await api('/api/admin/finance/usage?' + query.toString());
      const totals = data.totals || {};
      $('view-actions').innerHTML = form('usage-filter', [
        {name:'days', label:'区间', type:'select', options:[{value:'7',label:'近 7 天'},{value:'30',label:'近 30 天'},{value:'90',label:'近 90 天'}], value:String(usageDays)},
        {name:'org_id', label:'组织 ID（可空）', value:usageOrg, placeholder:'org_...'}
      ], '应用筛选') + `<div class="au-note au-note--tip"><b>财务口径</b><span>输入成本按 prompt_tokens × 输入单价估算；实际结算来自 gw_usage.amount_micros。缓存价未单独落列，估算按输入价计算。</span></div>`;
      if (!data.available) {
        $('view-content').innerHTML = stateCard({kind:'warn', title:'网关用量表还没有创建', hint:data.note || '先完成一次模型调用或运行数据库迁移。'});
        return;
      }
      $('view-content').innerHTML = `<div class="stats">${[['requests','请求'],['prompt_tokens','输入 token'],['cached_tokens','其中缓存命中'],['completion_tokens','输出 token'],['reasoning_tokens','其中推理 token'],['amount_micros','实际结算']].map(([key,label])=>`<div class="stat"><b class="au-num">${key.endsWith('_micros')?microsMoney(totals[key],4):fmtTokens(totals[key])}</b>${label}</div>`).join('')}</div>`
        + `<div class="au-note ${Math.abs(Number(totals.delta_micros||0)) > 0 ? 'au-note--warn' : ''}"><b>估算与结算差额 ${microsMoney(totals.delta_micros||0,4)}</b><span>输入成本 ${microsMoney(totals.input_micros,4)} + 输出成本 ${microsMoney(totals.output_micros,4)} = ${microsMoney(totals.estimated_micros,4)}；实际结算 ${microsMoney(totals.amount_micros,4)}。差额用于核对缓存价、取整与套餐覆盖，不直接改账。</span></div>`
        + `<div class="actions"><button type="button" id="usage-csv" class="quiet">导出当前明细 CSV</button><span class="hint">导出包含输入、缓存、输出、推理、单价、估算成本与实际结算。</span></div>`
        + panelTable('成本明细（按日 / 模型 / 组织）', data.rows, [
          ['day','日期'],['model','模型'],[r=>`<span class="code">${esc(r.org_id)}</span>`,'组织'],['requests','请求'],
          [r=>fmtTokens(r.prompt_tokens),'输入'],[r=>fmtTokens(r.cached_tokens),'缓存命中'],[r=>fmtTokens(r.completion_tokens),'输出'],[r=>fmtTokens(r.reasoning_tokens),'推理'],
          [r=>microsMoney(r.input_micros,4),'输入成本'],[r=>microsMoney(r.output_micros,4),'输出成本'],[r=>microsMoney(r.amount_micros,4),'实际结算']
        ], null, '当前区间没有真实调用记录。先完成一次模型调用。', '成本明细')
        + panelTable('按模型汇总', data.by_model, [
          ['key','模型'],['requests','请求'],[r=>fmtTokens(r.prompt_tokens),'输入'],[r=>fmtTokens(r.completion_tokens),'输出'],
          [r=>microsMoney(r.input_micros,4),'输入成本'],[r=>microsMoney(r.output_micros,4),'输出成本'],[r=>microsMoney(r.amount_micros,4),'实际结算']
        ], null, '暂无模型汇总。', '按模型汇总')
        + panelTable('按组织汇总', data.by_org, [
          [r=>`<span class="code">${esc(r.key)}</span>`,'组织'],['requests','请求'],[r=>fmtTokens(r.total_tokens),'Token'],[r=>microsMoney(r.amount_micros,4),'实际结算']
        ], null, '暂无组织汇总。', '按组织汇总')
        + `<div class="au-note"><b>读取口径</b><span>${esc(data.note || '')}</span></div>`;
      bind('usage-filter', async (f) => {
        const d = dataOf(f); usageDays = Number(d.days); usageOrg = (d.org_id || '').trim(); await render('usage');
      });
      $('usage-csv')?.addEventListener('click', () => {
        const header = ['日期','模型','组织','请求','输入','缓存命中','输出','推理','输入成本(元)','输出成本(元)','实际结算(元)'];
        const lines = [header.join(',')].concat(data.rows.map((r)=>[
          r.day, r.model, r.org_id, r.requests, r.prompt_tokens, r.cached_tokens, r.completion_tokens, r.reasoning_tokens,
          (Number(r.input_micros||0)/1e6).toFixed(6), (Number(r.output_micros||0)/1e6).toFixed(6), (Number(r.amount_micros||0)/1e6).toFixed(6)
        ].map((cell)=>`"${String(cell).replace(/"/g,'""')}"`).join(',')));
        const blob = new Blob(['\ufeff' + lines.join('\r\n')], {type:'text/csv;charset=utf-8'});
        const link = document.createElement('a'); link.href = URL.createObjectURL(blob); link.download = `marguerite-usage-${usageDays}d.csv`; link.click();
        setTimeout(()=>URL.revokeObjectURL(link.href), 1000);
        toast('CSV 已导出');
      });
    },
    async rewards() {
      const data = await api('/api/admin/rewards/overview' + (usageOrg ? ('?org_id=' + encodeURIComponent(usageOrg)) : ''));
      const totals = data.totals || {};
      const planRows = data.plans || [];
      $('view-actions').innerHTML = form('star-grant-form', [
        {name:'org_id', label:'组织 ID', required:true, placeholder:'org_...'},
        {name:'amount', label:'补发星辰', type:'number', min:1, required:true, placeholder:'100'},
        {name:'reason', label:'原因', required:true, value:'运营补发'}
      ], '补发星辰') + form('card-issue-form', [
        {name:'org_id', label:'组织 ID', required:true, placeholder:'org_...'},
        {name:'count', label:'张数', type:'number', min:1, max:100, value:'1'},
        {name:'expires_days', label:'有效天数', type:'number', min:1, value:'365'},
        {name:'reason', label:'原因', required:true, value:'运营发放'}
      ], '发放重置卡') + `<div class="actions"><button type="button" id="rewards-refresh" class="quiet">刷新账本</button></div>`;
      $('view-content').innerHTML = `<div class="stats">${[['stars','星辰总量'],['issued_cards','未使用重置卡'],['redeemed_cards','已兑重置卡']].map(([key,label])=>`<div class="stat"><b class="au-num">${num(totals[key]||0)}</b>${label}</div>`).join('')}</div>`
        + `<div class="au-note au-note--tip"><b>星辰与“倍”的换算</b><span>这里按 1 倍 = 1,000 星辰展示，方便运营口头沟通；实际发放以“每月赠送星辰”数字为准。重置卡价值以“恢复本期已用额度”为准，不折算成星辰。</span></div>`
        + `<div id="reset-card-result"></div>`
        + panelTable('套餐每月赠送', planRows, [
          [r=>`<b>${esc(r.name)}</b><br><span class="code">${esc(r.code)}</span>`,'套餐'],
          [r=>`${money(r.price_minor)} / ${({month:'月',year:'年',day:'天'})[r.quota_period]||esc(r.quota_period)}`,'价格 / 周期'],
          [r=>fmtTokens(r.token_quota),'含 token'],
          [r=>`<input data-stars-input="${esc(r.code)}" type="number" min="0" value="${esc(r.monthly_stars||0)}" style="width:110px" aria-label="${esc(r.code)} 每月星辰">`,'每月星辰'],
          [r=>`${(Number(r.monthly_stars||0)/STARS_PER_UNIT).toFixed(2)} 倍`,'折合倍数（1 倍=1,000）'],
          [r=>`<input data-cards-input="${esc(r.code)}" type="number" min="0" max="100" value="${esc(r.monthly_reset_cards||0)}" style="width:80px" aria-label="${esc(r.code)} 每月重置卡">`,'每月重置卡']
        ], r=>`<button data-save-stars="${esc(r.code)}">保存</button>`, '暂无套餐。', '套餐每月赠送')
        + panelTable('星辰余额', data.balances, [[r=>`<span class="code">${esc(r.org_id)}</span>`,'组织'], [r=>num(r.balance),'星辰'], [r=>r.updated_at_ms?msToDt(r.updated_at_ms):'—','更新时间']], null, '还没有组织获得星辰。', '星辰余额')
        + panelTable('重置卡', data.cards, [[r=>`<b>•••• ${esc(r.code_hint)}</b>`,'卡号尾号'], [r=>`<span class="code">${esc(r.org_id)}</span>`,'组织'], [r=>`<span class="pill ${r.status==='issued'?'ok':r.status==='redeemed'?'':'bad'}">${({issued:'未使用',redeemed:'已兑付',revoked:'已作废'})[r.status]||r.status}</span>`,'状态'], ['reason','原因'], [r=>r.created_at_ms?msToDt(r.created_at_ms):'—','发放时间'], [r=>r.expires_at_ms?msToDt(r.expires_at_ms):'长期','到期'], [r=>r.redeemed_by?esc(String(r.redeemed_by).slice(0,12)):'—','兑付人']], r=>r.status==='issued'?`<button class="danger" data-revoke-card="${esc(r.id)}">作废</button>`:'', '还没有重置卡。用上方表单发放。', '重置卡')
        + panelTable('星辰流水（最近 100 条）', data.ledger, [[r=>r.created_at_ms?msToDt(r.created_at_ms):'—','时间'], [r=>`<span class="code">${esc(r.org_id)}</span>`,'组织'], [r=>`<b class="${Number(r.delta)>=0?'':'error'}">${Number(r.delta)>=0?'+':''}${num(r.delta)}</b>`,'变动'], [r=>esc(({checkin:'签到',plan:'套餐赠送',admin:'后台补发',adjustment:'调整'})[r.kind]||r.kind),'类型'], [r=>clip(r.reason||'—',true),'原因']], null, '还没有星辰流水。', '星辰流水')
        + `<div class="au-note"><b>兑付规则</b><span>${esc(data.card_rule || '')} 重置卡口令只在发放时显示一次；列表只保留尾号。</span></div>`;
      bind('star-grant-form', async (f) => { const d = dataOf(f); const r = await api('/api/admin/rewards/grant', {method:'POST', json:{org_id:d.org_id, amount:Number(d.amount), reason:d.reason}}); return r.message || '已补发'; });
      bind('card-issue-form', async (f) => {
        const d = dataOf(f);
        const result = await api('/api/admin/rewards/cards', {method:'POST', json:{org_id:d.org_id, count:Number(d.count), expires_days:Number(d.expires_days), reason:d.reason}});
        const codes = (result.cards||[]).map((card)=>card.code);
        $('reset-card-result').innerHTML = `<div class="au-note au-note--warn"><b>口令只显示这一次，请现在复制</b><textarea readonly rows="${Math.min(8, Math.max(2, codes.length))}" style="width:100%;font-family:var(--mono);margin-top:8px" aria-label="新发放的重置卡口令">${esc(codes.join('\n'))}</textarea><div class="actions"><button type="button" id="copy-reset-codes">复制全部口令</button><span class="hint">共 ${codes.length} 张；关闭或刷新后无法再看明文。</span></div></div>`;
        $('copy-reset-codes')?.addEventListener('click', async () => { try { await navigator.clipboard.writeText(codes.join('\n')); toast('口令已复制'); } catch (_err) { toast('浏览器拒绝剪贴板，请手动选择文本', true); } });
        toast(result.message || '已发放');
        $('reset-card-result').scrollIntoView({behavior:'smooth', block:'nearest'});
      });
      $('rewards-refresh')?.addEventListener('click', () => render('rewards'));
      bindButtons('[data-save-stars]', async (el) => {
        const code = el.dataset.saveStars;
        const plan = planRows.find((item)=>item.code===code);
        const stars = Number(document.querySelector(`[data-stars-input="${code}"]`).value||0);
        const cards = Number(document.querySelector(`[data-cards-input="${code}"]`).value||0);
        if (!plan) return;
        try { await api(`/api/admin/billing/plans/${encodeURIComponent(code)}`, {method:'PUT', json:{price_minor:plan.price_minor, active:Boolean(plan.active), monthly_stars:stars, monthly_reset_cards:cards}}); toast('套餐赠送已保存'); await render('rewards'); }
        catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      });
      bindButtons('[data-revoke-card]', async (el) => { if (!confirm('作废这张未使用的重置卡？作废后账户侧无法兑付。')) return; try { await api(`/api/admin/rewards/cards/${encodeURIComponent(el.dataset.revokeCard)}/revoke`, {method:'POST'}); toast('已作废'); await render('rewards'); } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); } });
    },
    async economy() {
      const data = await api('/api/admin/ecosystem/economy');
      const s = data.settings || {};
      const preview = data.preview || {};
      const economyForm = form('economy-form', [
        {name:'points_per_cny', label:'多少积分 = ¥1', type:'number', min:1, value:String(s.points_per_cny ?? 100), hint:'积分与人民币的基准锚点；只用于余额/直接支付买入积分'},
        {name:'credit_to_points_bps', label:'余额/直接支付 → 积分（bp）', type:'number', min:0, max:10000, value:String(s.credit_to_points_bps ?? 10000), hint:'10000 = 不打折；低于 10000 表示买入时先扣价差'},
        {name:'exchange_min_credits_cents', label:'最小购买额（分）', type:'number', min:1, value:String(s.exchange_min_credits_cents ?? 100)},
        {name:'daily_exchange_cap_credits_cents', label:'每账户每日购买上限（分）', type:'number', min:1, value:String(s.daily_exchange_cap_credits_cents ?? 50000)},
        {name:'exchange_daily_operations', label:'每日购买笔数上限', type:'number', min:1, value:String(s.exchange_daily_operations ?? 20)},
        {name:'game_daily_earn_cap_points', label:'游戏每日产出上限（积分）', type:'number', min:0, value:String(s.game_daily_earn_cap_points ?? 3000), hint:'游戏只做玩法奖励；默认 3,000 分/日，远低于购买积分'},
        {name:'game_max_points_per_run_multiplier', label:'单局上限：入场积分倍数', type:'number', min:0, value:String(s.game_max_points_per_run_multiplier ?? 1)},
        {name:'game_max_points_per_run_flat', label:'单局上限：固定加值', type:'number', min:0, value:String(s.game_max_points_per_run_flat ?? 200)},
        {name:'game_credit_award_bps', label:'游戏结算附带余额（bp）', type:'number', min:0, max:10000, value:String(s.game_credit_award_bps ?? 0), hint:'默认 0：只发积分，余额只能由支付产生，避免二次铸币'},
        {name:'game_min_duration_seconds', label:'最短计收益时长（秒）', type:'number', min:0, max:7200, value:String(s.game_min_duration_seconds ?? 60), advanced:true},
        {name:'game_max_kill_rate_per_min', label:'每分钟击杀阈值', type:'number', min:1, value:String(s.game_max_kill_rate_per_min ?? 10), advanced:true},
        {name:'game_max_loot_per_kill', label:'单次击杀战利品上限', type:'number', min:1, value:String(s.game_max_loot_per_kill ?? 100000), advanced:true},
        {name:'game_max_kills', label:'单局击杀硬上限', type:'number', min:1, value:String(s.game_max_kills ?? 40), advanced:true},
        {name:'game_max_duration_seconds', label:'单局时长硬上限（秒）', type:'number', min:1, max:7200, value:String(s.game_max_duration_seconds ?? 7200), advanced:true},
        {name:'game_max_loot_value', label:'单局战利品硬上限', type:'number', min:1, value:String(s.game_max_loot_value ?? 2000000), advanced:true},
      ], '保存经济参数', '风控阈值');
      const statsHtml = `<div class="stats economy-stats">`
        + `<div class="stat"><b class="au-num">${num(preview.points_for_100_cents || 0)}</b>¥1 可买积分</div>`
        + `<div class="stat"><b class="au-num">¥${(Number(s.exchange_min_credits_cents || 0) / 100).toFixed(2)}</b>最小购买额</div>`
        + `<div class="stat"><b class="au-num">¥${(Number(s.daily_exchange_cap_credits_cents || 0) / 100).toFixed(0)}</b>每日购买上限</div>`
        + `<div class="stat"><b class="au-num">${num(s.game_daily_earn_cap_points || 0)}</b>游戏每日产出</div></div>`;
      const notesHtml = `<div class="au-note au-note--tip"><b>单向经济已启用</b><span>余额或第三方直接支付可以买入积分；积分不能兑换余额、现金或任何外部资产。服务端写锁串行处理“查上限→扣余额”，同一幂等键只落一笔，游戏结算必须带对局令牌。</span></div>`
        + `<div class="au-note"><b>当前规则预览</b><span>¥1 → ${num(preview.points_for_100_cents || 0)} 积分；单局游戏上限 = 入场积分 × ${num(s.game_max_points_per_run_multiplier || 0)} + ${num(s.game_max_points_per_run_flat || 0)}；每日游戏产出不超过 ${num(s.game_daily_earn_cap_points || 0)} 积分。修改后立即影响下一次购买与结算，不回溯历史账本。</span></div>`;
      const rulesHtml = `<div class="economy-rules" aria-label="经济参数说明">`
        + `<p class="mini-label">换算与边界</p>`
        + `<div class="economy-rule"><span>余额 / 直接支付 → 积分</span><b>分 × 基准 × bp ÷ 1,000,000</b><small>向下取整</small></div>`
        + `<div class="economy-rule"><span>积分 → 余额</span><b>禁止</b><small>接口 422 / 业务 403</small></div>`
        + `<div class="economy-rule"><span>游戏产出</span><b>10 + 击杀 × 3 + 战利品 ÷ 500 + 撤离 20</b><small>受单局与每日上限约束</small></div>`
        + `</div>`;
      $('view-actions').innerHTML = `<div class="economy-layout"><div class="economy-main">${economyForm}<div class="actions economy-refresh-row"><button type="button" id="economy-refresh" class="quiet">刷新配置</button><span class="hint">保存后立即生效，并写入管理员审计。</span></div></div><aside class="economy-side">${statsHtml}${notesHtml}${rulesHtml}</aside></div>`;
      $('view-content').innerHTML = '';
      bind('economy-form', async (f) => {
        const d = dataOf(f);
        const payload = {};
        ['points_per_cny','credit_to_points_bps','exchange_min_credits_cents','daily_exchange_cap_credits_cents','exchange_daily_operations','game_daily_earn_cap_points','game_max_points_per_run_multiplier','game_max_points_per_run_flat','game_credit_award_bps','game_min_duration_seconds','game_max_kill_rate_per_min','game_max_loot_per_kill','game_max_kills','game_max_duration_seconds','game_max_loot_value'].forEach((key) => { payload[key] = Number(d[key]); });
        await api('/api/admin/ecosystem/economy', {method:'PUT', json:payload});
        await render('economy');
        return '经济参数已保存并写审计';
      });
      $('economy-refresh')?.addEventListener('click', () => render('economy'));
    },
    async entitlements() {
      const [plans, bonuses, grants] = await Promise.all([
        api('/api/admin/billing/plans'),
        api('/api/admin/billing/recharge-bonuses'),
        api('/api/admin/billing/reset-cards/grants?limit=20'),
      ]);
      const periodLabels = {
        day: '每自然日', week: '每自然周', month: '每自然月', quarter: '每自然季',
        year: '每自然年', rolling: '滑动窗口', once: '仅首单', none: '不发放',
      };
      const periodOptions = Object.keys(periodLabels).map((value) => ({ value, label: periodLabels[value] }));
      const quotaOptions = [
        { value: 'day', label: '按日重置' }, { value: 'week', label: '按周重置' },
        { value: 'month', label: '按月重置' },
      ];
      const policyOptions = [
        { value: 'reject', label: '拒绝新绑定' }, { value: 'evict_oldest', label: '自动下最早设备' },
      ];
      const b = editingBonus;
      const toLocal = (ms) => {
        const d = new Date(Number(ms || Date.now()));
        const p = (n) => String(n).padStart(2, '0');
        return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
      };
      const grantStatus = { completed: ['ok', '已完成'], partial: ['warn', '部分失败'], failed: ['bad', '失败'], running: ['warn', '执行中'] };
      const filterText = (row) => {
        const f = row.filters || {};
        const parts = [];
        if ((f.plan_codes || []).length) parts.push(`档位 ${f.plan_codes.join('/')}`);
        parts.push(f.org_status === 'any' ? '全部状态' : (f.org_status === 'suspended' ? '停用组织' : '正常组织'));
        if (f.member_count_min != null || f.member_count_max != null) parts.push(`成员 ${f.member_count_min ?? 0}-${f.member_count_max ?? '∞'}`);
        return parts.join(' · ');
      };
      $('view-actions').innerHTML = form('bulk-cards-form', [
        { name: 'plan_codes', label: '限定档位（code，逗号分隔）', placeholder: 'cloud_starter, cloud_pro', hint: '留空 = 所有持有有效权益的组织' },
        { name: 'org_status', label: '组织状态', type: 'select', options: [{ value: 'active', label: '仅正常' }, { value: 'suspended', label: '仅停用' }, { value: 'any', label: '全部' }], value: 'active' },
        { name: 'member_min', label: '成员数下限', type: 'number', min: 0, placeholder: '不限' },
        { name: 'member_max', label: '成员数上限', type: 'number', min: 0, placeholder: '不限' },
        { name: 'count', label: '每个组织张数', type: 'number', min: 1, max: 100, value: '1' },
        { name: 'expires_days', label: '有效天数（可空）', type: 'number', min: 1, placeholder: '365' },
        { name: 'reason', label: '发放原因', value: '运营补偿' },
        { name: 'dry_run', label: '执行方式', type: 'select', options: [{ value: 'true', label: '先预览命中人群' }, { value: 'false', label: '直接发放' }], value: 'true' },
        { name: 'idempotency_key', label: '幂等键', value: `bulk-${Date.now()}`, hint: '同一键重复提交只产生一个批次；重试失败项请用下方批次按钮。', advanced: true },
      ], '执行群体发卡') + form('bonus-form', [
        { name: 'name', label: '规则名称', required: true, value: b?.name || '', placeholder: '充 ¥20 送 1 张重置卡' },
        { name: 'min_amount', label: '单笔实付满（元）', type: 'number', min: 1, step: '0.01', required: true, value: b ? String(Number(b.min_amount_minor) / 100) : '20' },
        { name: 'bonus_stars', label: '送星辰', type: 'number', min: 0, value: b ? String(b.bonus_stars) : '50' },
        { name: 'bonus_cards', label: '送重置卡', type: 'number', min: 0, value: b ? String(b.bonus_cards) : '1' },
        { name: 'starts_at', label: '开始时间', type: 'datetime-local', required: true, value: toLocal(b?.starts_at_ms || Date.now()) },
        { name: 'ends_at', label: '结束时间', type: 'datetime-local', required: true, value: toLocal(b?.ends_at_ms || (Date.now() + 7 * 86_400_000)) },
        { name: 'stackable', label: '是否叠加', type: 'select', options: [{ value: 'false', label: '不叠加（只取门槛最高一条）' }, { value: 'true', label: '可叠加（与其它可叠加规则同时生效）' }], value: b?.stackable ? 'true' : 'false' },
        { name: 'per_user_limit', label: '单用户上限（次）', type: 'number', min: 0, value: b ? String(b.per_user_limit || 0) : '0', hint: '0 = 活动期内不限次数' },
        { name: 'active', label: '状态', type: 'select', options: [{ value: 'true', label: '启用' }, { value: 'false', label: '停用' }], value: b && !b.active ? 'false' : 'true' },
        { name: 'priority', label: '优先级', type: 'number', value: b ? String(b.priority) : '0', advanced: true },
        { name: 'note', label: '备注', type: 'textarea', wide: true, value: b?.note || '', advanced: true },
      ], b ? '保存充值送规则' : '创建充值送规则') + `<div class="actions"><button type="button" id="ent-refresh" class="quiet">刷新档位与规则</button><button type="button" id="ent-run-due" class="quiet">立即执行到期待发</button></div>`;

      $('view-content').innerHTML =
        '<div class="au-note au-note--tip"><b>这一页回答四件事</b><span>档位的发卡节奏、额度重置与设备规则；一次操作覆盖哪些人群；充值送如何叠加与限次；每次批量发卡的批次与失败项。全部写同一套账本与审计。</span></div>'
        + '<div id="bulk-cards-result"></div>'
        + panelTable('档位权益', plans, [
          [r => `<b>${esc(r.name)}</b><br><span class="code">${esc(r.code)}</span>`, '档位'],
          [r => money(r.price_minor), '价格'],
          [r => `<input data-ent-stars="${esc(r.code)}" type="number" min="0" value="${esc(r.monthly_stars || 0)}" style="width:88px" aria-label="${esc(r.code)} 每周期星辰">`, '星辰/周期'],
          [r => `<input data-ent-cards="${esc(r.code)}" type="number" min="0" max="100" value="${esc(r.monthly_reset_cards || 0)}" style="width:76px" aria-label="${esc(r.code)} 每次发卡张数">`, '重置卡/次'],
          [r => `<select data-ent-period="${esc(r.code)}" aria-label="${esc(r.code)} 发放周期">${periodOptions.map(o => `<option value="${o.value}" ${r.reset_card_period === o.value ? 'selected' : ''}>${o.label}</option>`).join('')}</select>`, '发放周期'],
          [r => `<input data-ent-interval="${esc(r.code)}" type="number" min="1" max="365" value="${esc(r.reset_card_interval || 1)}" style="width:68px" aria-label="${esc(r.code)} 发放间隔"><br><span class="hint">自然周期=每 N 个周期；滑动窗口=天数</span>`, '间隔'],
          [r => `<select data-ent-quota="${esc(r.code)}" aria-label="${esc(r.code)} 额度重置周期">${quotaOptions.map(o => `<option value="${o.value}" ${r.quota_period === o.value ? 'selected' : ''}>${o.label}</option>`).join('')}</select>`, '额度重置'],
          [r => `<input data-ent-devices="${esc(r.code)}" type="number" min="1" max="100" value="${esc(r.max_devices || 1)}" style="width:64px" aria-label="${esc(r.code)} 设备上限">`, '设备上限'],
          [r => `<select data-ent-policy="${esc(r.code)}" aria-label="${esc(r.code)} 超限策略">${policyOptions.map(o => `<option value="${o.value}" ${r.device_limit_policy === o.value ? 'selected' : ''}>${o.label}</option>`).join('')}</select>`, '超限处置'],
        ], r => `<button data-save-ent="${esc(r.code)}">保存</button> <button class="quiet" data-period-grant="${esc(r.code)}">本周期发卡</button>`, '暂无档位。')
        + panelTable('充值送规则', bonuses, [
          [r => `<b>${esc(r.name)}</b><br><span class="code">${esc(r.id)}</span>`, '规则'],
          [r => `满 ${money(r.min_amount_minor)}`, '门槛'],
          [r => `+${num(r.bonus_stars)} 星辰 · +${num(r.bonus_cards)} 张卡`, '赠送'],
          [r => `${msToDt(r.starts_at_ms)} → ${msToDt(r.ends_at_ms)}`, '窗口'],
          [r => r.stackable ? '<span class="pill ok">可叠加</span>' : '<span class="pill">不叠加</span>', '叠加'],
          [r => r.per_user_limit ? `${num(r.per_user_limit)} 次` : '不限', '单用户上限'],
          [r => num(r.redeemed_count || 0), '已兑换'],
          [r => `<span class="pill ${r.active ? 'ok' : 'bad'}">${r.active ? '启用' : '停用'}</span>`, '状态'],
          [r => num(r.priority), '优先级'],
        ], r => `<button class="quiet" data-edit-bonus="${esc(r.id)}">编辑</button> <button class="quiet" data-bonus-active="${esc(r.id)}" data-active="${r.active ? '0' : '1'}">${r.active ? '下线' : '上线'}</button> <button class="quiet" data-bonus-redemptions="${esc(r.id)}">发放记录</button> <button class="danger" data-del-bonus="${esc(r.id)}">删除</button>`, '暂无充值送规则。用上方表单创建第一条。')
        + '<div id="bonus-redemptions-host"></div>'
        + '<div id="grant-detail-host"></div>'
        + panelTable('群体发卡批次', grants, [
          [r => `<span class="code">${esc(r.batch_id)}</span>`, '批次'],
          [r => `${esc(filterText(r))}<br><span class="hint">${esc(r.reason || '未填写原因')}</span>`, '人群与原因'],
          [r => `<span class="pill ${(grantStatus[r.status] || ['', r.status])[0]}">${(grantStatus[r.status] || ['', r.status])[1]}</span>`, '状态'],
          [r => `${num(r.succeeded_orgs)} / ${num(r.total_orgs)} 成功`, '组织'],
          [r => num(r.cards_issued), '已发卡'],
          [r => msToDt(r.created_at_ms), '时间'],
          [r => r.last_error ? `<span class="hint">${esc(r.last_error)}</span>` : '—', '最后错误'],
        ], r => `<button class="quiet" data-grant-detail="${esc(r.batch_id)}">明细</button>${r.failed_orgs ? ` <button data-grant-retry="${esc(r.batch_id)}">重试失败项</button>` : ''}`, '暂无批次。用上方表单先预览再发放。')
        + '<div class="au-note"><b>发放口径</b><span>周期发卡按「档位 + 周期键」幂等：同一周期重复点击不会重复发卡；购买套餐当月已发的卡视为本周期已发，周期任务不会补第二批。滑动窗口以组织首次获得该档位权益的时间为锚点。群体发卡明文口令只在本次结果里出现一次，列表只保留尾号；失败项按组织隔离，可单独重试。</span></div>';

      const bulkForm = $('bulk-cards-form');
      if (bulkForm) bulkForm.addEventListener('submit', async (event) => {
        event.preventDefault();
        try {
          const d = dataOf(bulkForm);
          const payload = {
            plan_codes: String(d.plan_codes || '').split(',').map((x) => x.trim()).filter(Boolean),
            org_status: d.org_status,
            member_count_min: d.member_min === '' || d.member_min == null ? null : Number(d.member_min),
            member_count_max: d.member_max === '' || d.member_max == null ? null : Number(d.member_max),
            count: Number(d.count || 1),
            reason: d.reason || '',
            dry_run: d.dry_run === 'true',
            expires_in_days: d.expires_days ? Number(d.expires_days) : null,
            idempotency_key: d.idempotency_key || '',
          };
          const result = await api('/api/admin/billing/reset-cards/bulk-grant', { method: 'POST', json: payload });
          const host = $('bulk-cards-result');
          if (result.dry_run) {
            host.innerHTML = `<div class="au-note au-note--warn"><b>预览：命中 ${num(result.orgs)} 个组织，将发放 ${num(result.cards)} 张</b><span>确认人群无误后，把「执行方式」改为「直接发放」再执行一次；预览不写任何口令。${result.truncated ? ' 已达到单批上限，缩小筛选条件后再执行剩余人群。' : ''}</span></div>`;
          } else {
            const lines = [];
            (result.groups || []).forEach((group) => group.cards.forEach((card) => lines.push(`${group.org_id}\t${card.code}`)));
            const duplicate = result.duplicate
              ? `<b>幂等键命中：本次没有重复发卡</b><span>批次 ${esc(result.batch_id)}，已发 ${num(result.cards)} 张。要补发失败项请到下方批次点「重试失败项」。</span>`
              : `<b>已发放 ${num(result.cards)} 张（${num(result.orgs)} 个组织）· 口令只显示这一次</b>${lines.length ? `<textarea readonly rows="${Math.min(10, Math.max(3, lines.length))}" style="width:100%;font-family:var(--mono);margin-top:8px" aria-label="本批重置卡口令">${esc(lines.join('\n'))}</textarea>` : ''}`;
            host.innerHTML = `<div class="au-note au-note--warn">${duplicate}<div class="actions">${lines.length ? '<button type="button" id="copy-bulk-codes">复制全部</button>' : ''}<button type="button" id="refresh-grants" class="quiet">刷新批次列表</button><span class="hint">批次 ${esc(result.batch_id || '')}；关闭或刷新后无法再看明文。</span></div></div>`;
            $('copy-bulk-codes')?.addEventListener('click', async () => {
              try { await navigator.clipboard.writeText(lines.join('\n')); toast('口令已复制'); }
              catch (_err) { toast('浏览器拒绝剪贴板，请手动选择文本', true); }
            });
            $('refresh-grants')?.addEventListener('click', () => render('entitlements'));
            toast(result.duplicate ? '幂等键命中，未重复发卡' : `已发放 ${result.cards} 张`);
          }
          host.scrollIntoView({ behavior: 'smooth', block: 'center' });
        } catch (err) {
          toast(UI.errorInfo ? UI.errorInfo(err).title : err.message, true);
        }
      });

      bind('bonus-form', async (f) => {
        const d = dataOf(f);
        const payload = {
          name: d.name,
          min_amount_minor: yuan(d.min_amount),
          bonus_stars: Number(d.bonus_stars || 0),
          bonus_cards: Number(d.bonus_cards || 0),
          starts_at_ms: new Date(d.starts_at).getTime(),
          ends_at_ms: new Date(d.ends_at).getTime(),
          stackable: d.stackable === 'true',
          per_user_limit: Number(d.per_user_limit || 0),
          active: d.active === 'true',
          priority: Number(d.priority || 0),
          note: d.note || '',
        };
        if (editingBonus) await api(`/api/admin/billing/recharge-bonuses/${encodeURIComponent(editingBonus.id)}`, { method: 'PUT', json: payload });
        else await api('/api/admin/billing/recharge-bonuses', { method: 'POST', json: payload });
        editingBonus = null;
      });

      $('ent-refresh')?.addEventListener('click', () => render('entitlements'));
      $('ent-run-due')?.addEventListener('click', async () => {
        if (!confirm('扫描所有启用档位，给持有有效权益的组织发放当前周期重置卡？同一周期幂等。')) return;
        try {
          const result = await api('/api/admin/billing/period-cards/run-due', { method: 'POST' });
          toast(result.cards ? `已发放 ${result.cards} 张` : '所有组织本周期均已发放');
          await render('entitlements');
        } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      });
      bindButtons('[data-save-ent]', async (el) => {
        const code = el.dataset.saveEnt;
        const plan = plans.find((item) => item.code === code);
        if (!plan) return;
        const stars = Number(document.querySelector(`[data-ent-stars="${code}"]`).value || 0);
        const cards = Number(document.querySelector(`[data-ent-cards="${code}"]`).value || 0);
        const devices = Number(document.querySelector(`[data-ent-devices="${code}"]`).value || 1);
        const period = document.querySelector(`[data-ent-period="${code}"]`).value;
        const interval = Number(document.querySelector(`[data-ent-interval="${code}"]`).value || 1);
        const quota = document.querySelector(`[data-ent-quota="${code}"]`).value;
        const policy = document.querySelector(`[data-ent-policy="${code}"]`).value;
        try {
          await api(`/api/admin/billing/plans/${encodeURIComponent(code)}`, {
            method: 'PUT',
            json: {
              price_minor: plan.price_minor, active: Boolean(plan.active),
              monthly_stars: stars, monthly_reset_cards: cards,
              max_devices: devices, device_limit_policy: policy,
              reset_card_period: period, reset_card_interval: interval,
              quota_period: quota,
            },
          });
          toast('档位权益已保存并生效');
          await render('entitlements');
        } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      });
      bindButtons('[data-period-grant]', async (el) => {
        const code = el.dataset.periodGrant;
        if (!confirm(`按当前周期给持有「${code}」的组织发放重置卡？同一周期重复点击不会重复发。`)) return;
        const result = await api(`/api/admin/billing/plans/${encodeURIComponent(code)}/grant-period-cards`, {
          method: 'POST', json: { dry_run: false },
        });
        toast(result.cards ? `已发放 ${result.cards} 张（${result.orgs} 个组织）` : '本周期已发放过，未重复发卡');
        await render('entitlements');
      });
      bindButtons('[data-edit-bonus]', async (el) => {
        editingBonus = bonuses.find((item) => item.id === el.dataset.editBonus) || null;
        await render('entitlements');
      });
      bindButtons('[data-bonus-active]', async (el) => {
        try {
          const active = el.dataset.active === '1';
          await api(`/api/admin/billing/recharge-bonuses/${encodeURIComponent(el.dataset.bonusActive)}/active`, {
            method: 'POST', json: { active },
          });
          toast(active ? '活动已上线' : '活动已下线');
          await render('entitlements');
        } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      });
      bindButtons('[data-bonus-redemptions]', async (el) => {
        const host = $('bonus-redemptions-host');
        try {
          const rows = await api(`/api/admin/billing/recharge-bonuses/${encodeURIComponent(el.dataset.bonusRedemptions)}/redemptions?limit=100`);
          host.innerHTML = panelTable('充值送发放记录', rows, [
            [r => `<span class="code">${esc(r.org_id)}</span>`, '组织'],
            [r => `<span class="code">${esc(r.user_id)}</span>`, '用户'],
            [r => money(r.amount_minor), '实付'],
            [r => `${num(r.bonus_stars)} 星辰 · ${num(r.bonus_cards)} 卡`, '赠送'],
            [r => msToDt(r.created_at_ms), '时间'],
          ], '暂无记录。');
          host.scrollIntoView({ behavior: 'smooth', block: 'center' });
        } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      });
      bindButtons('[data-grant-detail]', async (el) => {
        const host = $('grant-detail-host');
        try {
          const data = await api(`/api/admin/billing/reset-cards/grants/${encodeURIComponent(el.dataset.grantDetail)}`);
          host.innerHTML = `<div class="panel"><h3>批次 ${esc(data.batch_id)}</h3><p class="hint">${esc(filterText(data))} · ${esc(data.reason || '')}</p></div>`
            + panelTable('批次明细', data.items || [], [
              [r => `<span class="code">${esc(r.org_id)}</span>`, '组织'],
              [r => `<span class="pill ${r.status === 'issued' ? 'ok' : (r.status === 'failed' ? 'bad' : '')}">${esc(r.status)}</span>`, '状态'],
              [r => num(r.attempts), '尝试'],
              [r => num(r.cards_issued), '已发卡'],
              [r => r.error_code ? `${esc(r.error_code)}<br><span class="hint">${esc(r.error_message)}</span>` : '—', '错误'],
            ], '暂无明细。');
          host.scrollIntoView({ behavior: 'smooth', block: 'center' });
        } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      });
      bindButtons('[data-grant-retry]', async (el) => {
        try {
          const result = await api(`/api/admin/billing/reset-cards/grants/${encodeURIComponent(el.dataset.grantRetry)}/retry`, { method: 'POST' });
          toast(result.retried_orgs ? `已重试 ${result.retried_orgs} 个组织，补发 ${result.cards} 张` : '没有可重试的失败项');
          await render('entitlements');
        } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      });
      bindButtons('[data-del-bonus]', async (el) => {
        if (!confirm('删除这条充值送规则？已有发放记录的规则会被拒绝删除，请改用「下线」。')) return;
        try {
          await api(`/api/admin/billing/recharge-bonuses/${encodeURIComponent(el.dataset.delBonus)}`, { method: 'DELETE' });
          toast('规则已删除');
          await render('entitlements');
        } catch (error) { toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true); }
      });
    },
    async overview() { await renderOverview(); },
    async campaigns() {
      const rows=await api('/api/admin/campaigns'); const c=editingCampaign;
      $('view-actions').innerHTML=form('campaign-form',[
        {name:'id',label:'ID',required:true,value:c?.id||'',placeholder:'site-2026-12-launch'},{name:'title',label:'标题',required:true,value:c?.title||''},
        {name:'scope',label:'受众',type:'select',options:['all','individual','organization'],value:c?.scope},
        {name:'start',label:'开始（ISO8601，+08:00）',required:true,value:c?.start||'2026-11-01T00:00:00+08:00',hint:'例：2026-11-01T00:00:00+08:00'},
        {name:'end',label:'结束（ISO8601，+08:00）',required:true,value:c?.end||'2026-12-31T23:59:59+08:00',hint:'必须晚于开始时间'},
        {name:'visible_pages',label:'页面（逗号分隔）',required:true,value:(c?.visible_pages||['/index.html']).join(','),hint:'只能填官网页面白名单内的路径'},
        {name:'description',label:'活动描述',type:'textarea',wide:true,value:c?.description||'',hint:'官网活动位正文；为空则不展示'},
        {name:'cta_label',label:'CTA 文案',value:c?.cta_label||'',placeholder:'查看定价'},
        {name:'cta_url',label:'CTA 链接',value:c?.cta_url||'',placeholder:'/#pricing',hint:'站内路径或 https 链接'},
        {name:'discount_percent',label:'折扣（0-100，0=不折扣）',type:'number',min:0,max:100,value:c?.discount_percent??0},
        {name:'discount_code',label:'折扣码',value:c?.discount_code||''},
        {name:'discount_note',label:'折扣说明',value:c?.discount_note||''},
        {name:'note',label:'内部备注',type:'textarea',wide:true,value:c?.note||''}
      ],c?'保存活动':'创建活动');
      $('view-content').innerHTML=table(rows,[[r=>`<span class="code">${esc(r.id)}</span>`,'ID'],[r=>clip(r.title||'—'),'标题'],['start','开始'],['end','结束'],['scope','受众'],[r=>(r.visible_pages||[]).map(p=>esc(p)).join('<br>')||'—','页面']],r=>`<button data-edit="${esc(r.id)}" class="quiet">编辑</button> <button data-delete="${esc(r.id)}" data-title="${esc(r.title||'')}" class="danger">删除</button>`,'暂无活动。使用上方表单创建第一条活动。','活动');
      bind('campaign-form',async f=>{const d=dataOf(f);d.visible_pages=d.visible_pages.split(',').map(x=>x.trim()).filter(Boolean);d.discount_percent=Number(d.discount_percent||0);delete d.page;if(editingCampaign){await api(`/api/admin/campaigns/${editingCampaign.id}`,{method:'PUT',json:d});}else{await api('/api/admin/campaigns',{method:'POST',json:d});}editingCampaign=null;});
      bindButtons('[data-edit]',async el=>{editingCampaign=rows.find(r=>r.id===el.dataset.edit);await render('campaigns');});
      bindButtons('[data-delete]',async el=>{const title=el.dataset.title||'';if(confirm(`删除活动「${title || el.dataset.delete}」（${el.dataset.delete}）？删除后前台活动位立即消失，且无法恢复。`)){await api(`/api/admin/campaigns/${el.dataset.delete}`,{method:'DELETE'});await render('campaigns');}});
    },
    async tiers() {
      const rows=await api('/api/license-tiers'); const selected=rows[0];
      $('view-actions').innerHTML=`<label class="panel">编辑档位<select id="tier-select">${rows.map(r=>`<option value="${esc(r.id)}">${esc(r.id)} · ${esc(r.name)}</option>`).join('')}</select></label><div id="tier-form-slot"></div>`;
      const draw=t=>{$('tier-form-slot').innerHTML=form('tier-form',[{name:'name',label:'名称',required:true,value:t.name},{name:'price',label:'价格 CNY（留空为待定）',type:'number',step:'0.01',min:0,value:t.price??''},{name:'scope',label:'受众',type:'select',options:['individual','organization','all']},{name:'min_members',label:'最少自然人成员数',type:'number',min:0,value:t.min_members??''},{name:'max_members',label:'最多自然人成员数（≤20 含）',type:'number',min:0,value:t.max_members??''},{name:'features',label:'能力（逗号分隔，人读文案）',wide:true,value:(t.features||[]).join(',')},{name:'feature_keys',label:'门禁功能键（逗号分隔，留空=清除）',wide:true,value:(t.feature_keys||[]).join(',')},{name:'note',label:'备注',type:'textarea',wide:true,value:t.note}], '保存授权展示');
        bind('tier-form',async f=>{const d=dataOf(f);d.price=d.price===''?null:Number(d.price);d.currency='CNY';d.min_members=d.min_members===''?null:Number(d.min_members);d.max_members=d.max_members===''?null:Number(d.max_members);d.features=d.features.split(',').map(x=>x.trim()).filter(Boolean);d.feature_keys=d.feature_keys.split(',').map(x=>x.trim()).filter(Boolean);await api(`/api/admin/license-tiers/${t.id}`,{method:'PUT',json:d});});};
      draw(selected);$('tier-select').addEventListener('change',e=>draw(rows.find(r=>r.id===e.target.value)));
      $('view-content').innerHTML=table(rows,[['id','ID'],['name','名称'],[r=>r.price===null?'<span class="pill warn">待定</span>':`¥${Number(r.price).toFixed(2)}`,'价格'],['scope','受众'],[r=>clip((r.features||[]).join('；'),true),'展示能力'],[r=>(r.feature_keys||[]).map(k=>`<span class="code">${esc(k)}</span>`).join('<br>')||'—','feature_keys'],[r=>clip(r.note||'—',true),'备注']],r=>`<button data-revoke-tier="${esc(r.id)}" class="danger">吊销档位</button>`,'授权档位为空；请检查 db/seed.sql 初始化结果。','授权四档');
      bindButtons('[data-revoke-tier]',async el=>{if(confirm(`吊销档位 ${el.dataset.revokeTier}？新激活与在线续期将被拒绝。`)){await api(`/api/admin/license-tiers/${el.dataset.revokeTier}/revoke`,{method:'POST'});await render('tiers');}});
    },
    async users() {
      const [rows,tiers]=await Promise.all([api('/api/admin/users'),api('/api/license-tiers')]);
      $('view-actions').innerHTML=form('user-form',[{name:'email',label:'授权邮箱',type:'email',required:true,placeholder:'name@example.com'},{name:'password',label:'账号口令（至少 8 位）',type:'password',required:true,minlength:8,hint:'8 位以上；不与后台管理员口令共用'},{name:'tier_id',label:'授权档位',type:'select',options:tiers.map(t=>t.id)}], '创建用户并分配授权');
      $('view-content').innerHTML=table(rows,[['email','邮箱'],['tier_id','档位'],['license_status','状态'],['activated_at','激活时间'],['revoked_at','吊销时间']],r=>`<select data-user-tier="${esc(r.id)}">${tiers.map(t=>`<option value="${esc(t.id)}" ${t.id===r.tier_id?'selected':''}>${esc(t.id)}</option>`).join('')}</select> <button data-change-tier="${esc(r.id)}">改档</button> ${r.license_status==='active'?`<button data-revoke-user="${esc(r.id)}" class="danger">吊销授权</button>`:''}`);
      bind('user-form',async f=>{await api('/api/admin/users',{method:'POST',json:dataOf(f)});});
      bindButtons('[data-change-tier]',async el=>{const tier_id=document.querySelector(`[data-user-tier="${el.dataset.changeTier}"]`).value;await api(`/api/admin/users/${el.dataset.changeTier}/license`,{method:'PUT',json:{tier_id}});await render('users');});
      bindButtons('[data-revoke-user]',async el=>{if(confirm('吊销该用户授权？其在线续期 access token 同时失效。')){await api(`/api/admin/users/${el.dataset.revokeUser}/license/revoke`,{method:'POST'});await render('users');}});
    },
    async assets() {
      const rows=await api('/api/admin/assets');
      $('view-actions').innerHTML=`<form id="asset-form" class="panel"><div class="form-grid">${['id','kind','license','min_kernel','name','version'].map(n=>`<label>${n}<input name="${n}" required></label>`).join('')}<label class="wide">description<textarea name="description" placeholder="可选：说明资产用途、版本差异与离线注意事项"></textarea></label><label class="wide">bundle 文件<input name="file" type="file" accept=".zip,.marguerite-bundle" required></label></div><div class="actions"><button>上传并进入审核</button></div></form>`;
      $('view-content').innerHTML=table(rows,[['id','ID'],[r=>clip(r.name||r.id),'名称'],['kind','类型'],['status','状态'],['visibility','可见性'],[r=>bytes(r.size),'大小'],[r=>`<span class="code">${esc(r.sha256)}</span>`,'SHA256']],r=>`<select data-visibility="${esc(r.id)}">${['public','private','organization'].map(v=>`<option value="${v}" ${v===r.visibility?'selected':''}>${v}</option>`).join('')}</select> <button data-save-visibility="${esc(r.id)}" class="quiet">保存可见性</button> <button data-review="approved" data-id="${esc(r.id)}">批准</button> <button data-review="rejected" data-id="${esc(r.id)}" class="danger">拒绝</button>`);
      $('asset-form').addEventListener('submit',async e=>{e.preventDefault();const fd=new FormData(e.target);const file=fd.get('file');const meta={};['id','kind','license','min_kernel','name','version','description'].forEach(k=>meta[k]=fd.get(k));const body=new FormData();body.append('metadata',JSON.stringify(meta));body.append('file',file);try{await api('/api/admin/assets',{method:'POST',body});await render('assets');toast('上传成功，等待审核');}catch(err){toast(UI.errorInfo?UI.errorInfo(err).title:err.message,true);}});
      bindButtons('[data-review]',async el=>{
        const approved = el.dataset.review==='approved';
        if(!confirm(approved?`批准资产 ${el.dataset.id}？批准后按可见性对用户开放。`:`拒绝资产 ${el.dataset.id}？拒绝原因会展示给上传者。`)) return;
        await api(`/api/admin/assets/${el.dataset.id}/review`,{method:'POST',json:{status:el.dataset.review,note:approved?'后台审核通过':'后台审核拒绝'}});
        await render('assets');
      });
      bindButtons('[data-save-visibility]',async el=>{const visibility=document.querySelector(`[data-visibility="${el.dataset.saveVisibility}"]`).value;await api(`/api/admin/assets/${el.dataset.saveVisibility}/visibility`,{method:'PUT',json:{visibility}});await render('assets');});
    },
    async stats() {
      const [summary,rows]=await Promise.all([api('/api/stats/summary'),api('/api/admin/downloads')]);
      let meteringEnabled=false;
      try{meteringEnabled=!!(await api('/api/admin/billing/overview')).multitenant_enabled;}catch(_err){meteringEnabled=false;}
      $('view-actions').innerHTML=`<div class="stats">${[['assets_total','资产总数'],['downloads_total','下载总数'],['campaigns_active','当前活动']].map(x=>`<div class="stat"><b class="au-num">${num(summary[x[0]] ?? 0)}</b>${x[1]}</div>`).join('')}</div><p class="hint">数据来源：${esc(summary.source || '未知')}；计数直接来自数据库，不做估算。</p>`
        +(meteringEnabled?form('metering-form',[{name:'org_id',label:'组织 ID',required:true},{name:'unit',label:'计费单元',type:'select',options:['token','edg_cache']}], '查询计量'):'<div class="panel hint">计量查询属于内测多租户能力，当前未启用（MARGUERITE_MULTITENANT_ENABLED=false），入口已隐藏。</div>');
      $('view-content').innerHTML=(meteringEnabled?'<div id="metering-result" class="panel hint">输入组织与计费单元后查询。UNMETERED 只显示未知，不显示 0。</div>':'')+table(rows,[['at','时间'],['asset_id','资产'],[r=>`<span class="code">${esc(r.ip_hash)}</span>`,'IP 摘要']]);
      if(meteringEnabled)$('metering-form').addEventListener('submit',async e=>{e.preventDefault();const host=$('metering-result');host.setAttribute('aria-busy','true');host.textContent='正在查询计量…';try{const d=dataOf(e.target);const r=await api(`/api/v1/admin/orgs/${encodeURIComponent(d.org_id)}/metering/${d.unit}`);const savings=r.savings_display==='UNKNOWN_PARTIAL_COVERAGE'?'未知（存在未计量路径）':r.savings_display==='NO_DATA'?'无数据':r.savings_display;host.setAttribute('aria-busy','false');host.innerHTML=`<h3>计量结果</h3><p>节省：<b>${esc(savings)}</b>；host 已知轮次：${num(r.host_known_model_tool_rounds ?? 0)}；未计量事件：${num(r.unmetered_events ?? 0)}；未接线事件：${num(r.not_evaluated_events ?? 0)}；无决策事件：${num(r.native_no_decision_events ?? 0)}</p>`;}catch(err){const info=UI.errorInfo?UI.errorInfo(err):{title:err.message,hint:''};host.removeAttribute('aria-busy');host.innerHTML=`<h3>查询失败</h3><p>${esc(info.title)}</p>${info.hint?`<p>${esc(info.hint)}</p>`:''}`;toast(info.title,true);}});
    },
    async email() {
      const [config,logs]=await Promise.all([api('/api/admin/smtp'),api('/api/admin/email/logs')]);
      $('view-actions').innerHTML=form('smtp-form',[{name:'host',label:'SMTP host',value:config.host},{name:'port',label:'端口',type:'number',required:true,value:config.port},{name:'tls',label:'STARTTLS',type:'select',options:['true','false']},{name:'username',label:'用户名',value:config.username},{name:'password',label:'密码（留空保持不变）',type:'password'},{name:'from_address',label:'发件人',value:config.from_address},{name:'reply_to',label:'回信地址',value:config.reply_to},{name:'mail_mode',label:'投递模式',type:'select',options:[{value:'sandbox',label:'sandbox（不真实发送，仅调试链接）'},{value:'smtp',label:'smtp（真实发送）'}],value:config.mail_mode||'sandbox',hint:'只填 SMTP 不切 smtp，验证邮件仍不会真实投递'}], '保存 SMTP')+form('email-form',[{name:'type',label:'模板',type:'select',options:['registration_verification','review_notification','invite','marketing']},{name:'recipient',label:'收件人',required:true},{name:'data',label:'模板变量 JSON',type:'textarea',wide:true,value:'{}'}], '发送并记录');
      $('view-content').innerHTML=`<div class="au-note ${config.delivers_mail?'au-note--tip':'au-note--warn'}"><b>投递状态：${esc(config.mail_mode||'unknown')}</b><span>${esc(config.detail||'')}</span></div>`+table(logs,[['at','时间'],['type','类型'],['recipient','收件人'],['result','结果'],['failure_reason','失败原因']]);
      bind('smtp-form',async f=>{const d=dataOf(f);d.port=Number(d.port);d.tls=d.tls==='true';await api('/api/admin/smtp',{method:'PUT',json:d});});
      bind('email-form',async f=>{
        const d=dataOf(f);
        try { d.data=JSON.parse(d.data||'{}'); }
        catch(_err){ throw new Error('模板变量不是合法 JSON：请检查引号、逗号与括号，例如 {"code":"ABC"}'); }
        await api('/api/admin/email/send',{method:'POST',json:d});
      });
      const sendButton=$('email-form').querySelector('button[type="submit"]');
      if(!config.configured){sendButton.disabled=true;$('email-form').insertAdjacentHTML('beforeend','<p class="error">SMTP_NOT_CONFIGURED：先填写 SMTP 主机、端口和发件地址；当前不会发送邮件。</p>');}else{$('email-form').insertAdjacentHTML('beforeend','<p class="hint">配置已保存但尚未验证；成功仅表示 SMTP 服务器已接受。</p>');}
    },
    async payment() {
      const [config,site]=await Promise.all([api('/api/admin/payment'),api('/api/admin/site')]);
      const siteForm = form('site-form',[{name:'site_base_url',label:'站点域名 / 对外基址（可空）',wide:true,value:site.site_base_url}], '保存站点基址');
      const paymentForm = form('payment-form',[
        {name:'mchid',label:'微信商户号',value:config.mchid,autocomplete:'off',placeholder:'10 位纯数字商户号',hint:'微信支付商户平台的商户号（纯数字），不是账号名'},
        {name:'appid',label:'AppID',value:config.appid,autocomplete:'off',placeholder:'wx + 16 位字符，共 18 位',hint:'微信开放平台的 AppID，以 wx 开头；填管理员账号名会被服务端拒绝'},
        {name:'api_v3_key',label:'APIv3 密钥（留空不变）',type:'password',autocomplete:'new-password'},
        {name:'cert_path',label:'商户私钥证书路径',value:config.cert_path,wide:true,autocomplete:'off',placeholder:'服务器上的证书绝对路径，例如 /etc/marguerite/certs/apiclient_key.pem',hint:'留空表示保持已保存的值；证书须先上传到服务器'},
        {name:'platform_cert_path',label:'微信平台证书路径（回调验签）',value:config.platform_cert_path,wide:true,autocomplete:'off',hint:'可选；留空表示保持已保存的值。未配置时回调一律拒绝（不会跳过验签）'},
        {name:'cert_serial',label:'证书序列号',value:config.cert_serial,autocomplete:'off'},
        {name:'notify_url',label:'回调 URL',wide:true,value:config.notify_url,autocomplete:'off',hint:'必须是 https 公网地址；留空表示保持已保存的值'}
      ], '保存支付参数');
      $('view-actions').innerHTML=`<div class="payment-layout"><div class="payment-column">`
        + `<div class="panel hint">当前：${config.configured?'微信 Native 支付参数已填全，真实下单在官网套餐与账户中心':'支付参数未填全，系统不会创建支付订单'}；mode=${esc(config.mode)}${(!config.configured && config.issues && config.issues.length)?'；缺失/无效：'+esc(config.issues.map(i=>i.reason).join('；')):''}</div>`
        + siteForm
        + `<div class="panel hint">生效地址：${esc(site.effective_base_url)}${site.warning?`；${esc(site.warning)}`:''}</div>`
        + `</div><div class="payment-column payment-column--wide">${paymentForm}</div></div>`;
      $('view-content').innerHTML=`<div class="panel"><div class="actions"><a class="button" href="/pro.html#plans" target="_blank" rel="noopener">打开前台套餐</a><a class="button quiet" href="/account/#orders" target="_blank" rel="noopener">查看账户订单</a></div><p class="hint" style="margin-top:10px">${config.configured?'支付参数已填全。前台可选择余额抵扣或第三方支付；余额不足部分才创建第三方待支付订单，支付成功回调后自动发放权益。':'PAYMENT_NOT_CONFIGURED：支付参数未填全，前台只展示余额支付；不会用沙箱或假成功替代真实支付。'} 密钥只写入本机 .env，读取时脱敏，保存后需重启服务生效。</p></div>`;
      bind('site-form',async f=>{await api('/api/admin/site',{method:'PUT',json:dataOf(f)});});
      bind('payment-form',async f=>{const d=dataOf(f);await api('/api/admin/payment',{method:'PUT',json:d});});
    },
    async siteinfo() {
      const [info, signing] = await Promise.all([api('/api/admin/site-info'), api('/api/admin/code-signing')]);
      const INFO_LABELS = {icp_number:'ICP 备案号', contact_email:'联系邮箱', contact_qq:'QQ', contact_wechat:'微信', contact_phone:'联系电话', contact_address:'联系地址'};
      const icpForm = form('icp-form', [
        {name:'icp_number', label:'ICP 备案号', value: info.icp_number, autocomplete:'off', placeholder:'京ICP备12345678号-1', hint:'留空表示未备案，前台不显示。格式：省份简称 + ICP备 + 数字 + 号，可带 -N 后缀'}
      ], '保存备案号');
      const contactForm = form('contact-form', [
        {name:'contact_email', label:'联系邮箱', value: info.contact_email, autocomplete:'off', placeholder:'admin@gxggm.com', hint:'只填要公开的邮箱；留空不显示'},
        {name:'contact_qq', label:'QQ', value: info.contact_qq, autocomplete:'off', hint:'5–12 位数字；留空不显示'},
        {name:'contact_wechat', label:'微信', value: info.contact_wechat, autocomplete:'off', hint:'微信号；留空不显示'},
        {name:'contact_phone', label:'联系电话', value: info.contact_phone, autocomplete:'off', hint:'留空不显示'},
        {name:'contact_address', label:'联系地址', value: info.contact_address, wide:true, autocomplete:'off', hint:'留空不显示'}
      ], '保存联系方式');
      let signingStatus;
      if (!signing.configured) {
        signingStatus = '代码签名：未配置。下载页继续显示“安装包未做代码签名，请核对 SHA-256”。';
      } else {
        signingStatus = '代码签名：' + esc(signing.status);
        if (signing.provider) signingStatus += '；提供方：' + esc(signing.provider);
        if (signing.expiry) signingStatus += '；证书到期日：' + esc(signing.expiry);
        if (signing.days_to_expiry !== null && signing.days_to_expiry !== undefined) signingStatus += signing.days_to_expiry < 0 ? '（已过期 ' + (-signing.days_to_expiry) + ' 天）' : '（剩余 ' + signing.days_to_expiry + ' 天）';
        if (signing.cert_file_exists === false) signingStatus += '；服务器上找不到证书文件，请检查路径';
      }
      const signingForm = form('signing-form', [
        {name:'provider', label:'证书提供方 / 颁发机构', value: signing.provider, autocomplete:'off', placeholder:'例如 DigiCert / Sectigo', hint:'留空表示未配置'},
        {name:'cert_path', label:'证书文件路径', value: signing.cert_path, wide:true, autocomplete:'off', placeholder:'/etc/marguerite/certs/code-signing.pfx', hint:'证书文件在服务器上的绝对路径；须先把证书文件上传到服务器'},
        {name:'thumbprint', label:'证书指纹', value: signing.thumbprint, autocomplete:'off', placeholder:'SHA-1 40 位或 SHA-256 64 位十六进制，可含冒号分隔', hint:'可选；用于核对证书身份'},
        {name:'expiry', label:'证书到期日', value: signing.expiry, autocomplete:'off', placeholder:'2027-06-30', hint:'YYYY-MM-DD；到期前 30 天起显示“即将过期”'},
        {name:'note', label:'备注', value: signing.note, type:'textarea', wide:true, autocomplete:'off', placeholder:'例如：证书办理进度、保管方式、续费提醒', hint:'仅后台可见，不展示给前台'}
      ], '保存签名安排');
      $('view-actions').innerHTML = `<div class="payment-layout"><div class="payment-column">`
        + `<div class="panel hint">当前：${info.configured ? '站点信息已填写' : '站点信息未填写，页脚不显示备案号与联系方式'}${info.missing && info.missing.length ? '；未填：' + esc(info.missing.map(k => INFO_LABELS[k] || k).join('、')) : ''}</div>`
        + icpForm
        + contactForm
        + `</div><div class="payment-column payment-column--wide"><div class="panel hint">${signingStatus}</div>${signingForm}</div></div>`;
      $('view-content').innerHTML = `<div class="panel"><p class="hint" style="margin-top:0">保存后须重启后端生效；值只写入本机 .env。证书只登记“安排”：下载页的“安装包未做代码签名”提示，在真正签发的安装包上架前保持不变；签发后请随安装包一起更新下载页文案。</p></div>`;
      bind('icp-form', async f => { await api('/api/admin/site-info', {method:'PUT', json: dataOf(f)}); });
      bind('contact-form', async f => { await api('/api/admin/site-info', {method:'PUT', json: dataOf(f)}); });
      bind('signing-form', async f => { await api('/api/admin/code-signing', {method:'PUT', json: dataOf(f)}); });
    },
    async applications() {
      const [apps,invites,trials,tiers]=await Promise.all([api('/api/admin/applications'),api('/api/admin/invites'),api('/api/admin/trials'),api('/api/license-tiers')]);
      $('view-actions').innerHTML='<div class="au-action-wide"><h2>申请队列</h2>'+table(apps,[['email','邮箱'],[r=>clip(r.reason||'—',true),'理由'],['status','状态'],['created_at','申请时间']],r=>(r.status==='pending'?`<select data-app-tier="${esc(r.id)}" aria-label="选择档位">${tiers.map(t=>`<option value="${esc(t.id)}">${esc(t.id)}</option>`).join('')}</select> <button data-app="approved" data-id="${esc(r.id)}">通过并发码</button> <button data-app="rejected" data-id="${esc(r.id)}" class="danger">拒绝</button>`:`<button data-notify="review_notification" data-email="${esc(r.email)}" class="quiet">发送审核通知</button>`),'暂无申请。公开申请入口提交后会出现在这里。','申请')+'</div>';
      $('view-content').innerHTML='<h2>邀请码</h2>'+table(invites,[['email','邮箱'],['tier_id','档位'],[r=>`<span class="code">${esc(r.code)}</span>`,'邀请码'],['expires_at','过期时间'],['used_at','使用时间'],['revoked_at','吊销时间']],r=>(!r.used_at&&!r.revoked_at?`<button data-revoke="${esc(r.code)}" class="danger">吊销</button> `:'')+`<button data-notify="invite" data-email="${esc(r.email)}" class="quiet">发送邀请邮件</button>`,'暂无邀请码。审核通过申请后会按所选档位生成一次性邀请码。','邀请码')+'<h2>试用记录</h2>'+table(trials,[['email','邮箱'],['status','状态'],['started_at','开始'],['expires_at','结束']],null,'暂无试用记录。试用兑换后出现在这里。','试用记录');
      bindButtons('[data-app]',async el=>{
        const approved=el.dataset.app==='approved';
        const tier_id=document.querySelector(`[data-app-tier="${el.dataset.id}"]`).value;
        if(!confirm(approved?`通过该申请并按 ${tier_id} 生成一次性邀请码？`:'拒绝该申请？申请人会收到审核结果通知。')) return;
        await api(`/api/admin/applications/${el.dataset.id}/review`,{method:'POST',json:{status:el.dataset.app,note:'后台审核',tier_id}});
        await render('applications');
      });
      bindButtons('[data-revoke]',async el=>{if(!confirm(`吊销邀请码 ${el.dataset.revoke}？吊销后无法再用于激活。`)) return;await api(`/api/admin/invites/${encodeURIComponent(el.dataset.revoke)}/revoke`,{method:'POST'});await render('applications');});
      bindButtons('[data-notify]',async el=>{const type=el.dataset.notify;let data={};if(type==='review_notification'){const row=apps.find(item=>item.email===el.dataset.email);data={status:row.status,note:row.review_note||''};}else{const row=invites.find(item=>item.email===el.dataset.email);data={code:row.code,expires_at:row.expires_at};}await api('/api/admin/email/send',{method:'POST',json:{type,recipient:el.dataset.email,data}});});
    },
    async plans() {
      const [rows,catalog]=await Promise.all([api('/api/admin/billing/plans'),api('/api/admin/billing/features/catalog')]);
      const selected=editingPlan?rows.find(p=>p.code===editingPlan):rows[0];
      $('view-actions').innerHTML=`<label class="panel">选择计划<select id="plan-select">${rows.map(p=>`<option value="${esc(p.code)}" ${selected&&p.code===selected.code?'selected':''}>${esc(p.code)} · v${esc(p.version)}</option>`).join('')}</select></label>`+(selected?form('plan-form',[{name:'name',label:'档位名称',value:selected.name},{name:'price',label:'价格（元）',type:'number',step:'0.01',min:0,required:true,value:(Number(selected.price_minor)/100).toFixed(2),hint:selected.contact_sales?'合同档填 0；前台显示“定制/联系运营”，不会显示 0 元':''},{name:'token_quota',label:'月度 token 额度（原始个数）',type:'number',min:0,step:'1',value:String(selected.token_quota??0),hint:'例：3000000 = 300 万 token；不能填 3 或 300'},{name:'quota_period',label:'额度周期',type:'select',options:['month','week','day'],value:selected.quota_period||'month'},{name:'rpm',label:'RPM 上限',type:'number',min:0,step:'1',value:String(selected.tier_rpm??selected.rpm??0)},{name:'concurrency',label:'并发上限',type:'number',min:0,step:'1',value:String(selected.tier_concurrency??selected.concurrency??0)},{name:'key_limit',label:'密钥上限（-1 = 不限）',type:'number',min:-1,step:'1',value:String(selected.tier_key_limit??selected.key_limit??0)},{name:'max_devices',label:'桌面设备上限',type:'number',min:1,step:'1',value:String(selected.max_devices??1)},{name:'model_ids',label:'模型白名单（逗号分隔，* = 全部已发布）',wide:true,value:(selected.model_ids||[]).join(','),hint:'必须使用目录里的模型 ID；* 只代表全部已发布模型'},{name:'active',label:'启用',type:'select',options:['true','false'],value:String(!!selected.active)},{name:'features',label:'权益 key（逗号分隔）',wide:true,value:(selected.features||[]).join(','),hint:'只能填能力目录里的 key'}],'保存计划'):'');
      $('view-content').innerHTML=table(rows,[['code','计划'],['name','名称'],['version','版本'],[r=>r.contact_sales?'合同价':money(r.price_minor),'价格'],[r=>fmtTokens(r.token_quota),'月度额度'],[r=>num(r.tier_rpm??r.rpm??0),'RPM'],[r=>num(r.tier_concurrency??r.concurrency??0),'并发'],[r=>((r.model_ids||[]).includes('*')?'全部已发布':(r.model_ids||[]).join(', ')||'—'),'模型'],[r=>yesNo(!!r.purchase_enabled),'可自助购买'],[r=>yesNo(!!r.active),'启用'],[r=>(r.features||[]).map(k=>`<span class="code">${esc(k)}</span>`).join('<br>')||'—','权益']],r=>`<button data-plan-edit="${esc(r.code)}" class="quiet">编辑</button>`,'暂无云端计划；检查 002 迁移与种子数据。','云端计划');
      if($('plan-select'))$('plan-select').addEventListener('change',e=>{editingPlan=e.target.value;render('plans');});
      if($('plan-form'))bind('plan-form',async f=>{const d=dataOf(f);await api(`/api/admin/billing/plans/${encodeURIComponent(selected.code)}`,{method:'PUT',json:{name:d.name.trim(),price_minor:yuan(d.price),token_quota:Number(d.token_quota),quota_period:d.quota_period,rpm:Number(d.rpm),concurrency:Number(d.concurrency),key_limit:Number(d.key_limit),max_devices:Number(d.max_devices),model_ids:d.model_ids.split(',').map(x=>x.trim()).filter(Boolean),active:d.active==='true',features:d.features.split(',').map(x=>x.trim()).filter(Boolean)}});});
      bindButtons('[data-plan-edit]',async el=>{editingPlan=el.dataset.planEdit;await render('plans');});
    },
    async billing() {
      const d=await api('/api/admin/billing/overview'); const c=d.counts;
      $('view-actions').innerHTML=`<div class="stats">${[['orgs','组织',c.orgs],['users','用户',c.users],['orders','订单',c.orders],['paid_orders','已支付',c.paid_orders],['active_entitlements','有效权益',c.active_entitlements],['active_trials','进行中试用',c.active_trials]].map(x=>`<div class="stat"><b class="au-num">${num(x[2] ?? 0)}</b>${x[1]}</div>`).join('')}</div><p class="panel hint">支付渠道：${esc(d.channel.mode)} · ${esc(d.channel.warning)}；金额以分存储、以元展示。</p>`;
      const moneyCards=[['gross_paid_minor','累计已支付'],['refunded_minor','累计已退款'],['balance_liability_minor','用户余额负债']].map(x=>`<div class="stat"><b>${money(d.money[x[0]])}</b>${x[1]}</div>`).join('');
      const issues=d.reconcile.issues.length?panelTable('对账差异',d.reconcile.issues,[['type','类型'],[r=>JSON.stringify(r),'详情']]):'<div class="panel ok">对账通过：账户余额=分录汇总，借贷平衡，优惠码与配额账本一致。</div>';
      $('view-content').innerHTML=`<div class="stats">${moneyCards}</div>`+panelTable('订单状态',d.order_status,[['status','状态'],[r=>statusPill(r.status),'标签'],['n','数量']],null,'暂无订单状态；创建订单后出现。')+issues+panelTable('最近订单',d.recent_orders,[[r=>clip(r.id,true),'订单'],[r=>`<span class="code">${esc((r.org_id||'').slice(0,8))}</span>`,'组织'],['plan_code','计划'],[r=>money(r.amount_minor),'原价'],[r=>money(r.payable_minor),'应付'],[r=>statusPill(r.status),'状态']],r=>`<button class="quiet" data-order-open="${esc(r.id)}">详情</button>`,'暂无订单。后台下单或沙箱支付后出现在这里。');
      bindButtons('[data-order-open]',async el=>{location.hash=`order=${el.dataset.orderOpen}`;await render('orders');});
    },
    async mtusers() {
      const orgs=await api('/api/admin/billing/orgs');
      $('view-actions').innerHTML=form('org-search',[{name:'q',label:'搜索组织 ID / 名称 / owner 邮箱',wide:true}],'查询')+'<div id="org-detail"></div>';
      $('view-content').innerHTML=table(orgs,[[r=>`<span class="code">${esc(r.id)}</span>`,'组织 ID'],[r=>clip(r.name||'—'),'名称'],['owner_email','Owner'],[r=>money(r.balance_minor),'余额'],[r=>num(r.member_count),'成员'],[r=>num(r.order_count),'订单']],r=>`<button data-org="${esc(r.id)}" class="quiet">查看</button>`,'暂无组织。客户端注册或后台创建后出现。','组织');
      $('org-search').addEventListener('submit',async e=>{e.preventDefault();try{const q=new FormData(e.target).get('q')||'';const rows=await api('/api/admin/billing/orgs?q='+encodeURIComponent(q));$('view-content').innerHTML=rows.length?table(rows,[[r=>`<span class="code">${esc(r.id)}</span>`,'组织 ID'],[r=>clip(r.name||'—'),'名称'],['owner_email','Owner'],[r=>money(r.balance_minor),'余额'],[r=>num(r.order_count),'订单']],r=>`<button data-org="${esc(r.id)}" class="quiet">查看</button>`,'没有匹配的组织；清空关键词看全部。','组织搜索结果'):empty('没有匹配的组织。清空关键词或换 ID / 邮箱再试。');bindButtons('[data-org]',openOrg);}catch(err){toast(UI.errorInfo?UI.errorInfo(err).title:err.message,true);}});
      bindButtons('[data-org]',openOrg);
      async function openOrg(target){const id=typeof target==='string'?target:target.dataset.org;const d=await api('/api/admin/billing/orgs/'+encodeURIComponent(id));
        $('org-detail').innerHTML=`<div class="panel"><h3>${esc(d.org.name)} · <span class="code">${esc(d.org.id)}</span></h3><p>余额 ${money(d.balance.balance_minor)}；成员 ${num(d.members.length)}；有效权益 ${num(d.entitlements.filter(x=>x.status==='active').length)}</p><div class="form-grid"><form id="topup-form" class="panel"><h3>充值</h3><label>金额（元）<input name="amount" type="number" min="0.01" step="0.01" required placeholder="100.00"></label><label>备注<input name="memo" maxlength="200"></label><div class="actions"><button>充值</button></div></form><form id="adjust-form" class="panel"><h3>调账</h3><label>金额（元，可为负）<input name="delta" type="number" step="0.01" required placeholder="-10.00"></label><label>原因<input name="reason" required maxlength="200" value="后台调账"></label><div class="actions"><button class="quiet">调账</button></div></form></div></div>`
          +panelTable('当前档位与权益边界',d.tier?[d.tier]:[],[['id','档位'],['name','名称'],['source','来源'],[r=>num(r.rpm),'RPM'],['max_concurrency','并发'],[r=>esc(((r.allowed_models||[]).includes('*')?'全部':(r.allowed_models||[]).join(', '))||'—'),'模型白名单'],[r=>esc((r.asset_visibility||[]).join(', ')||'—'),'资产可见性'],['channel_scope','渠道归属'],['wallet_mode','钱包模式'],['key_limit','密钥上限'],[r=>esc(r.plan_code||'—'),'计划'],[r=>r.plan_token_quota!=null?num(r.plan_token_quota):'—','含额度（token）'],[r=>r.entitlement_ends_at_ms?msToDt(r.entitlement_ends_at_ms):'—','到期']],null,'该组织尚未绑定档位；可在“订单与履约”下单或发放试用。')
          +`<form id="quota-form" class="panel"><h3>调整组织额度（当前周期）</h3><div class="form-grid"><label>单元<select name="unit">${(d.quota.length?d.quota.map(q=>q.unit):['token','edg_cache']).map(u=>`<option value="${esc(u)}">${esc(u)}</option>`).join('')}</select></label><label>调整量（可为负）<input name="delta" type="number" required placeholder="1000"></label><label>原因<input name="reason" required maxlength="200" value="后台调整额度"></label></div><div class="actions"><button>调整并回读</button></div></form>`
          +panelTable('当前周期额度',d.quota,[['unit','单元'],[r=>num(r.granted),'授予'],[r=>num(r.consumed),'已用'],[r=>num(r.granted-r.consumed),'可用'],[r=>r.period_start_ms?msToDt(r.period_start_ms):'—','周期开始'],[r=>r.period_end_ms?msToDt(r.period_end_ms):'—','周期结束'],[r=>r.hard_limit!=null?num(r.hard_limit):'—','硬上限'],['overage_policy','超额策略']],null,'当前周期没有额度记录。发放套餐或调整额度后出现。')
          +panelTable('网关密钥与 RPM',d.keys,[['id','密钥 ID'],[r=>`<span class="code">${esc((r.user_id||'组织级').slice(0,ID_PREVIEW_CHARS))}</span>`,'用户'],[r=>clip(r.name||'—'),'名称'],['prefix','前缀'],[r=>num(r.rpm),'RPM'],[r=>r.revoked_at_ms?'<span class="pill bad">已吊销</span>':'<span class="pill ok">有效</span>','状态']],r=>`<input data-rpm-input="${esc(r.id)}" type="number" min="0" step="1" value="${esc(r.rpm)}" style="width:90px" aria-label="RPM"> <button data-rpm-save="${esc(r.id)}">保存 RPM</button>`,'该组织还没有网关密钥。签发后可按密钥调整 RPM。')
          +panelTable('成员',d.members,[[r=>`<span class="code">${esc(r.user_id.slice(0,ID_PREVIEW_CHARS))}</span>`,'用户 ID'],['email','邮箱'],[r=>`<input data-user-name="${esc(r.user_id)}" maxlength="40" value="${esc(r.display_name||'')}" placeholder="展示名" style="width:130px" aria-label="展示名">`,'展示名'],[r=>`<input data-user-avatar="${esc(r.user_id)}" value="${esc(r.avatar||'')}" placeholder="头像 URL / data:image" style="width:190px" aria-label="头像">`,'头像'],[r=>`<span class="pill">${esc(r.role)}</span>`,'角色']],r=>`<button data-user-save="${esc(r.user_id)}">保存资料</button>`,'该组织暂无成员。')
          +panelTable('能力（生效）',d.features.filter(f=>f.enabled),[['feature_key','能力'],['category','分类'],[r=>yesNo(r.enabled),'状态'],[r=>esc((r.sources||[]).map(s=>s.source).join(', ')||'—'),'来源']],null,'没有生效能力。发放权益或后台授权后出现。')
          +panelTable('权益',d.entitlements,[['plan_code','计划'],['plan_version','版本'],['status','状态'],[r=>r.starts_at_ms?msToDt(r.starts_at_ms):'—','开始'],[r=>r.ends_at_ms?msToDt(r.ends_at_ms):'—','结束']],null,'暂无权益记录。')
          +panelTable('试用',d.trials,[['id','ID'],['plan_code','计划'],['status','状态'],[r=>r.ends_at_ms?msToDt(r.ends_at_ms):'—','到期']],null,'暂无试用记录。')
          +panelTable('流水（最近 50）',d.ledger,[[r=>r.created_at_ms?msToDt(r.created_at_ms):'—','时间'],['direction','方向'],[r=>money(r.amount_minor),'金额'],[r=>clip(r.reason||'—',true),'原因'],[r=>money(r.balance_after_minor),'余额快照'],['actor_type','操作者类型']],null,'暂无余额流水。');
        const run=async(fn)=>{try{await fn();await openOrg(id);toast('已写入并回读校验');}catch(err){toast(UI.errorInfo?UI.errorInfo(err).title:err.message,true);}};
        $('topup-form').addEventListener('submit',e=>{e.preventDefault();const f=new FormData(e.target);const amount=yuan(f.get('amount'));if(!confirm(`向 ${d.org.name} 充值 ¥${(amount/100).toFixed(2)}？会写入余额与借贷分录。`)) return;run(async()=>{const r=await api(`/api/admin/billing/orgs/${encodeURIComponent(id)}/balance/topup`,{method:'POST',json:{amount_minor:amount,memo:f.get('memo')||''}});if(r.duplicate)toast('幂等命中：未重复加钱');});});
        $('adjust-form').addEventListener('submit',e=>{e.preventDefault();const f=new FormData(e.target);const delta=yuan(f.get('delta'));if(!confirm(`调账 ${delta>=0?'+':''}¥${(delta/100).toFixed(2)}？请确认原因已写清。`)) return;run(async()=>{await api(`/api/admin/billing/orgs/${encodeURIComponent(id)}/balance/adjust`,{method:'POST',json:{delta_minor:delta,reason:f.get('reason')}});});});
        $('quota-form').addEventListener('submit',e=>{e.preventDefault();const f=new FormData(e.target);const delta=Number(f.get('delta'));if(!Number.isFinite(delta)||delta===0){toast('调整量必须是非零数字',true);return;}run(async()=>{const r=await api(`/api/admin/billing/orgs/${encodeURIComponent(id)}/quota/adjust`,{method:'POST',json:{unit:f.get('unit'),delta,reason:f.get('reason')}});if(r.duplicate)toast('幂等命中：额度未重复调整');});});
        bindButtons('[data-rpm-save]',async el=>{const input=document.querySelector(`[data-rpm-input="${el.dataset.rpmSave}"]`);const rpm=Number(input.value);if(!Number.isFinite(rpm)||rpm<0){toast('RPM 必须是不小于 0 的整数',true);input.focus();return;}await api(`/api/admin/billing/orgs/${encodeURIComponent(id)}/rpm`,{method:'POST',json:{key_id:el.dataset.rpmSave,rpm}});await openOrg(id);toast('RPM 已写入并回读校验');});
        bindButtons('[data-user-save]',async el=>{const uid=el.dataset.userSave;const name=document.querySelector(`[data-user-name="${uid}"]`).value;const avatar=document.querySelector(`[data-user-avatar="${uid}"]`).value;await api(`/api/admin/billing/users/${encodeURIComponent(uid)}/profile`,{method:'PUT',json:{display_name:name,avatar}});await openOrg(id);toast('用户资料已保存并回读');});
        $('org-detail').scrollIntoView({behavior:'smooth',block:'start'});
      }
    },
    async orders() {
      const [rows,plans]=await Promise.all([api('/api/admin/billing/orders'),api('/api/admin/billing/plans')]);
      $('view-actions').innerHTML=form('order-form',[{name:'org_id',label:'组织 ID',required:true,placeholder:'org_...'},{name:'plan_code',label:'计划',type:'select',options:(plans.length?plans.map(p=>p.code):['—'])},{name:'coupon_codes',label:'优惠码（逗号分隔，可空）',placeholder:'WELCOME10'},{name:'use_balance',label:'使用余额',type:'select',options:['false','true']}],'后台下单')+'<div class="panel hint">支付渠道：沙箱（仅本地演示与对账，不产生真实扣款）。</div><div id="order-detail"></div>';
      $('view-content').innerHTML='<form id="order-filter" class="panel"><label>状态<select name="status">'+[['','全部'],['pending','待支付'],['paid','已支付'],['refunded','已退款'],['cancelled','已取消'],['failed','异常'],['anomaly','异常待处理']].map(([s,l])=>`<option value="${s}">${l}</option>`).join('')+'</select></label><label>组织 ID<input name="org_id" placeholder="org_..."></label><div class="actions"><button class="quiet">筛选</button></div></form><div id="order-list">'+table(rows,[[r=>clip(r.id,true),'订单'],[r=>`<span class="code">${esc((r.org_id||'').slice(0,8))}</span>`,'组织'],['plan_code','计划'],[r=>money(r.amount_minor),'原价'],[r=>money(r.payable_minor),'应付'],[r=>statusPill(r.status),'状态'],['provider','渠道']],r=>`<button data-order="${esc(r.id)}" class="quiet">详情</button>${r.status==='pending'?` <button data-pay="${esc(r.id)}">沙箱支付</button> <button data-cancel="${esc(r.id)}" class="danger">取消</button>`:''}${r.status==='paid'?` <button data-refund="${esc(r.id)}" class="danger">退款</button>`:''}`,'暂无订单。选择组织并下单，或用沙箱支付推进一步。','订单')+'</div>';
      bind('order-form',async f=>{const d=dataOf(f);await api('/api/admin/billing/orders',{method:'POST',json:{org_id:d.org_id,plan_code:d.plan_code,coupon_codes:(d.coupon_codes||'').split(',').map(x=>x.trim()).filter(Boolean),use_balance:d.use_balance==='true'}});});
      $('order-filter').addEventListener('submit',async e=>{e.preventDefault();try{const f=new FormData(e.target);const q=new URLSearchParams();if(f.get('status'))q.set('status',f.get('status'));if(f.get('org_id'))q.set('org_id',f.get('org_id'));const list=await api('/api/admin/billing/orders?'+q.toString());$('order-list').innerHTML=table(list,[[r=>clip(r.id,true),'订单'],['org_id','组织'],['plan_code','计划'],[r=>money(r.payable_minor),'应付'],[r=>statusPill(r.status),'状态']],r=>`<button data-order="${esc(r.id)}" class="quiet">详情</button>`,'没有符合筛选条件的订单。清空条件可看全部。','订单筛选结果');bindButtons('[data-order]',openOrder);toast(`筛选到 ${list.length} 笔订单`);}catch(err){toast(UI.errorInfo?UI.errorInfo(err).title:err.message,true);}});
      const openOrder=async(el)=>{const id=el.dataset.order;const d=await api('/api/admin/billing/orders/'+encodeURIComponent(id));$('order-detail').innerHTML=`<div class="panel"><h3>订单 ${esc(d.id)}</h3><p>${statusPill(d.status)}；原价 ${money(d.amount_minor)}；优惠 ${money(d.discount_minor)}；余额抵扣 ${money(d.balance_applied_minor)}；应付 ${money(d.payable_minor)}；已退 ${money(d.refunded_amount_minor)}</p><p class="hint">${esc(d.sandbox_warning||'沙箱渠道，不产生真实扣款。')}</p></div>`+panelTable('状态跃迁',d.transitions,[[r=>r.created_at_ms?msToDt(r.created_at_ms):'—','时间'],['from_status','从'],['to_status','到'],['actor_type','操作者类型'],[r=>clip(r.reason||'—',true),'原因']],null,'暂无状态跃迁。')+panelTable('支付事件',d.payment_events,[[r=>r.received_at_ms?msToDt(r.received_at_ms):'—','时间'],['event_id','事件'],['event_type','类型']],null,'暂无支付事件。')+panelTable('履约回执',d.receipts,[[r=>r.created_at_ms?msToDt(r.created_at_ms):'—','时间'],['action','动作'],['plan_code','计划'],[r=>num(r.token_quota),'token'],[r=>num(r.edg_quota),'edg'],['status','状态']],null,'暂无履约回执。')+panelTable('退款',d.refunds,[[r=>r.created_at_ms?msToDt(r.created_at_ms):'—','时间'],['channel','渠道'],[r=>money(r.amount_minor),'金额'],['status','状态'],['provider_ref','渠道单号']],null,'无退款记录。');};
      bindButtons('[data-order]',openOrder);
      const pendingOrder = new URLSearchParams(location.hash.replace(/^#/, '')).get('order');
      if (pendingOrder) {
        await openOrder({ dataset: { order: pendingOrder } });
        $('order-detail')?.scrollIntoView({ behavior: 'smooth', block: 'start' });
        history.replaceState(null, '', location.pathname + location.search);
      }
      bindButtons('[data-pay]',async el=>{if(!confirm('沙箱支付会推进订单为已支付并发放权益，且不能回退。继续？')) return;await api(`/api/admin/billing/orders/${el.dataset.pay}/sandbox-pay`,{method:'POST'});await render('orders');toast('沙箱支付已完成');});
      bindButtons('[data-refund]',async el=>{if(confirm('全额退款并回收权益？')){await api(`/api/admin/billing/orders/${el.dataset.refund}/refund`,{method:'POST'});await render('orders');toast('退款完成，权益已回收');}});
      bindButtons('[data-cancel]',async el=>{if(confirm('取消该待支付订单？')){await api(`/api/admin/billing/orders/${el.dataset.cancel}/cancel`,{method:'POST'});await render('orders');}});
    },
    async balances() {
      $('view-actions').innerHTML=form('balance-lookup',[{name:'org_id',label:'组织 ID',required:true}],'查询余额与流水');
      $('view-content').innerHTML='<div class="panel hint">余额账户按贷方为正；每笔业务都有借方与贷方分录，可用“商业概览”对账。</div><div id="balance-detail"></div>';
      $('balance-lookup').addEventListener('submit',async e=>{e.preventDefault();try{const f=new FormData(e.target);const id=f.get('org_id');const [b,l]=await Promise.all([api('/api/admin/billing/orgs/'+encodeURIComponent(id)),api('/api/admin/billing/orgs/'+encodeURIComponent(id)+'/ledger')]);$('balance-detail').innerHTML=`<div class="panel"><h3>${esc(b.org.name)}</h3><p class="money">${money(b.balance.balance_minor)}</p><p class="hint">${esc(b.balance.currency)} · 组织 <span class="code">${esc(b.org.id)}</span></p></div>`+panelTable('流水',l,[[r=>r.created_at_ms?msToDt(r.created_at_ms):'—','时间'],['entry_group','分录组'],['direction','方向'],[r=>money(r.amount_minor),'金额'],[r=>money(r.balance_after_minor),'余额快照'],[r=>clip(r.reason||'—',true),'原因'],['actor_type','操作者类型']],null,'该组织暂无余额流水。');}catch(err){toast(UI.errorInfo?UI.errorInfo(err).title:err.message,true);}});
    },
    async coupons() {
      const rows=await api('/api/admin/billing/coupons');
      const now=new Date(); const later=new Date(now.getTime()+30*86400000);
      $('view-actions').innerHTML=form('coupon-form',[{name:'code',label:'码',required:true},{name:'name',label:'名称',required:true},{name:'kind',label:'类型',type:'select',options:['percent','amount']},{name:'value',label:'值（percent 填百分比 / amount 填元）',required:true},{name:'min_amount',label:'门槛（元）',value:'0'},{name:'max_discount',label:'最大减免（元，可空）'},{name:'valid_from',label:'生效时间',type:'datetime-local',value:msToDt(now.getTime())},{name:'valid_to',label:'失效时间',type:'datetime-local',value:msToDt(later.getTime())},{name:'total_limit',label:'总次数（可空）'},{name:'per_user_limit',label:'单组织次数',value:'1'},{name:'stack_group',label:'互斥组',value:'default'},{name:'stackable',label:'可叠加',type:'select',options:['false','true']}],'创建优惠码')+form('coupon-quote',[{name:'org_id',label:'组织 ID',required:true},{name:'amount',label:'订单金额（元）',required:true},{name:'codes',label:'优惠码（逗号分隔）',required:true}],'试算减免');
      $('view-content').innerHTML=table(rows,[[r=>`<span class="code">${esc(r.code)}</span>`,'码'],[r=>clip(r.name||'—'),'名称'],['kind','类型'],[r=>r.kind==='percent'?`${(Number(r.value)/100).toFixed(1)}%`:`¥${(Number(r.value)/100).toFixed(2)}`,'值'],[r=>money(r.min_amount_minor),'门槛'],[r=>num(r.used_count),'已用'],[r=>num(r.per_user_limit),'单组织上限'],['stack_group','互斥组'],[r=>yesNo(!!r.active),'状态']],r=>r.active?`<button data-disable="${esc(r.code)}" class="danger">停用</button>`:'','暂无优惠码。创建后会出现在这里。','优惠码');
      bind('coupon-form',async f=>{const d=dataOf(f);const kind=d.kind;const raw=Number(d.value);await api('/api/admin/billing/coupons',{method:'POST',json:{code:d.code,name:d.name,kind,value:kind==='percent'?Math.round(raw*100):yuan(raw),min_amount_minor:yuan(d.min_amount),max_discount_minor:d.max_discount===''?null:yuan(d.max_discount),valid_from_ms:dtToMs(d.valid_from),valid_to_ms:dtToMs(d.valid_to),total_limit:d.total_limit===''?null:Number(d.total_limit),per_user_limit:Number(d.per_user_limit||1),stack_group:d.stack_group||'default',stackable:d.stackable==='true',active:true}});});
      $('coupon-quote').addEventListener('submit',async e=>{e.preventDefault();try{const d=Object.fromEntries(new FormData(e.target).entries());const r=await api(`/api/admin/billing/coupons/quote?org_id=${encodeURIComponent(d.org_id)}&amount_minor=${yuan(d.amount)}&codes=${encodeURIComponent(d.codes)}`);$('view-content').insertAdjacentHTML('afterbegin',`<div class="panel ok">试算：减免 ${money(r.discount_minor)}，应付 ${money(yuan(d.amount)-r.discount_minor)}；明细 ${esc(r.items.map(i=>i.code+' -'+money(i.discount_minor)).join('，')||'无')}</div>`);}catch(err){toast(err.message,true);}});
      bindButtons('[data-disable]',async el=>{if(confirm(`停用优惠码 ${el.dataset.disable}？`)){await api(`/api/admin/billing/coupons/${encodeURIComponent(el.dataset.disable)}/disable`,{method:'POST'});await render('coupons');}});
    },
    async trials() {
      const [rows,referrals,plans,catalog,gift]=await Promise.all([api('/api/admin/billing/trials'),api('/api/admin/billing/referrals'),api('/api/admin/billing/plans'),api('/api/admin/billing/features/catalog'),api('/api/admin/billing/registration-gift')]);
      const planOptions=plans.map(p=>({value:p.code,label:`${p.name||p.code} · ${p.code}`}));
      if(gift.plan_code&&!planOptions.some(p=>p.value===gift.plan_code)) planOptions.unshift({value:gift.plan_code,label:gift.plan_code});
      $('view-actions').innerHTML=form('registration-gift-form',[{name:'enabled',label:'新账号注册赠礼',type:'select',options:[{value:'true',label:'开启：注册即送'},{value:'false',label:'关闭：不送试用'}],value:String(gift.enabled)},{name:'plan_code',label:'赠送计划',type:'select',options:planOptions,value:gift.plan_code},{name:'days',label:'赠送天数',type:'number',value:String(gift.days),min:'1',max:'3650'},{name:'feature_keys',label:'附加能力（可多选，Ctrl/⌘）',type:'select',options:[],value:'',advanced:true},{name:'reason',label:'本次调整原因',value:'后台调整注册赠礼',maxlength:'300',advanced:true}],'保存注册赠礼配置')+form('user-gift-form',[{name:'email',label:'用户邮箱或用户 ID',required:true,wide:true,placeholder:'member@example.com'},{name:'org_id',label:'组织 ID（多组织用户必填）',placeholder:'org_...'},{name:'plan_code',label:'会员计划',type:'select',options:planOptions},{name:'days',label:'赠送天数',type:'number',value:'30',min:'1',max:'3650'},{name:'feature_keys',label:'附加能力（可多选，Ctrl/⌘）',type:'select',options:[],advanced:true},{name:'reason',label:'赠送原因',value:'管理员赠送会员',maxlength:'300',advanced:true}],'赠送会员 / 时长 / 能力')+form('trial-form',[{name:'org_id',label:'组织 ID（原有试用入口）',required:true},{name:'plan_code',label:'计划',type:'select',options:planOptions},{name:'days',label:'天数',type:'number',value:'14',max:'3650'}],'按组织发放试用')+'<div class="actions"><button id="expire-trials" class="quiet">扫描到期试用</button></div>';
      document.querySelectorAll('form select[name="feature_keys"]').forEach(featureSelect=>{featureSelect.multiple=true;featureSelect.size=Math.min(6,Math.max(2,catalog.length));catalog.forEach(c=>{const opt=document.createElement('option');opt.value=c.key;opt.textContent=`${c.name||c.key} · ${c.key}`;if(featureSelect.form?.id==='registration-gift-form'&&(gift.feature_keys||[]).includes(c.key)) opt.selected=true;featureSelect.appendChild(opt);});});
      bind('registration-gift-form',async f=>{
        const d=dataOf(f);
        const featureKeys=Array.from(f.elements.feature_keys?.selectedOptions||[]).map(o=>o.value);
        await api('/api/admin/billing/registration-gift',{method:'PUT',json:{enabled:d.enabled==='true',plan_code:d.plan_code,days:Number(d.days),feature_keys:featureKeys,reason:d.reason||'后台调整注册赠礼'}});
        return d.enabled==='true'?`注册赠礼已保存：${d.days} 天 · ${d.plan_code}`:'注册赠礼已关闭；新注册账号不再自动获得试用订单与权益';
      });
      $('view-content').innerHTML=panelTable('试用 / 赠送',rows,[['id','ID'],[r=>clip(r.org_name||'—'),'组织'],['plan_code','计划'],['days','天数'],['status','状态'],[r=>r.ends_at_ms?msToDt(r.ends_at_ms):'—','到期'],[r=>r.created_at_ms?msToDt(r.created_at_ms):'—','创建']],r=>r.status==='active'?`<button data-revoke-trial="${esc(r.id)}" class="danger">撤销</button>`:'','暂无试用或赠送。发放后出现在这里。')+panelTable('推荐',referrals,[[r=>r.created_at_ms?msToDt(r.created_at_ms):'—','时间'],['code','码'],['referrer_org_id','邀请方'],['invitee_org_id','被邀请方'],['status','状态'],[r=>money(r.reward_minor),'奖励']],null,'暂无推荐记录。被邀请组织首单支付后入账。');
      bind('user-gift-form',async f=>{
        const d=dataOf(f);const keyword=String(d.email||'').trim();
        const users=await api('/api/admin/billing/users?q='+encodeURIComponent(keyword)+'&limit=20');
        const user=users.find(u=>u.email.toLowerCase()===keyword.toLowerCase())||(users.length===1?users[0]:null);
        if(!user) throw new Error('没有找到唯一用户：请输入完整邮箱，或从搜索结果复制用户 ID');
        const featureKeys=Array.from(f.elements.feature_keys?.selectedOptions||[]).map(o=>o.value);
        const result=await api(`/api/admin/billing/users/${encodeURIComponent(user.id)}/gift`,{method:'POST',json:{org_id:d.org_id||'',plan_code:d.plan_code,days:Number(d.days),feature_keys:featureKeys,reason:d.reason||'管理员赠送会员'}});
        return `已向 ${user.email} 的组织赠送 ${result.trial.days} 天，到期 ${msToDt(result.trial.ends_at_ms)}`;
      });
      bind('trial-form',async f=>{const d=dataOf(f);await api('/api/admin/billing/trials',{method:'POST',json:{org_id:d.org_id,plan_code:d.plan_code,days:Number(d.days)}});});
      $('expire-trials').addEventListener('click',()=>api('/api/admin/billing/trials/expire',{method:'POST'}).then(r=>{toast(`已到期 ${r.expired} 个试用 / 赠送`);render('trials');}).catch(err=>toast(err.message,true)));
      bindButtons('[data-revoke-trial]',async el=>{if(confirm('撤销并回收该笔未使用额度与能力？')){await api(`/api/admin/billing/trials/${el.dataset.revokeTrial}/revoke`,{method:'POST'});await render('trials');}});
    },
    async features() {
      const [catalog]=await Promise.all([api('/api/admin/billing/features/catalog')]);
      $('view-actions').innerHTML=form('feature-lookup',[{name:'org_id',label:'组织 ID',required:true},{name:'user_id',label:'用户 ID（可空）'}],'查询生效能力')+form('feature-grant',[{name:'subject_type',label:'对象',type:'select',options:['org','user']},{name:'subject_id',label:'对象 ID',required:true},{name:'feature_key',label:'能力',type:'select',options:catalog.map(c=>c.key)},{name:'enabled',label:'开关',type:'select',options:['true','false']},{name:'ends_at',label:'到期（可空）',type:'datetime-local'},{name:'reason',label:'原因',value:'后台调整'}],'授权/关闭')+form('feature-revoke',[{name:'subject_type',label:'对象',type:'select',options:['org','user']},{name:'subject_id',label:'对象 ID',required:true},{name:'feature_key',label:'能力',type:'select',options:catalog.map(c=>c.key)},{name:'reason',label:'原因',value:'后台撤销'}],'撤销后台授权')+'<div id="feature-detail"></div>';
      $('view-content').innerHTML=panelTable('能力目录',catalog,[[r=>`<span class="code">${esc(r.key)}</span>`,'Key'],['name','名称'],['category','分类'],[r=>yesNo(!!r.default_enabled),'默认']],null,'能力目录为空；检查 003 迁移与种子数据。');
      $('feature-lookup').addEventListener('submit',async e=>{e.preventDefault();try{const f=new FormData(e.target);const q=new URLSearchParams({org_id:f.get('org_id')});if(f.get('user_id'))q.set('user_id',f.get('user_id'));const list=await api('/api/admin/billing/features?'+q.toString());$('feature-detail').innerHTML=panelTable('生效能力',list,[['feature_key','能力'],[r=>yesNo(r.enabled),'状态'],['explicit','后台强制'],[r=>esc(r.sources.map(s=>s.source).join(', ')),'来源']]);}catch(err){toast(err.message,true);}});
      bind('feature-grant',async f=>{const d=dataOf(f);await api('/api/admin/billing/features/grant',{method:'POST',json:{subject_type:d.subject_type,subject_id:d.subject_id,feature_key:d.feature_key,enabled:d.enabled==='true',ends_at_ms:d.ends_at?dtToMs(d.ends_at):null,reason:d.reason}});});
      bind('feature-revoke',async f=>{const d=dataOf(f);if(!confirm(`撤销 ${d.subject_type} ${d.subject_id} 的能力 ${d.feature_key}？撤销立即生效。`)) return false;await api('/api/admin/billing/features/revoke',{method:'POST',json:{subject_type:d.subject_type,subject_id:d.subject_id,feature_key:d.feature_key,reason:d.reason}});});
    },
    async eco() {
      const [summary, queue, payouts, runs] = await Promise.all([
        api('/api/eco/admin/summary'),
        api('/api/eco/admin/queue?status=pending_review'),
        api('/api/eco/admin/payouts'),
        api('/api/eco/admin/runs?status=flagged'),
      ]);
      $('view-actions').innerHTML = '<div class="actions"><button type="button" data-open-view="economy">经济与积分参数</button><button type="button" class="quiet" id="eco-refresh">刷新生态数据</button></div>';
      const pending = queue.items || [];
      const payoutRows = payouts.items || [];
      const flagged = runs.items || [];
      $('view-content').innerHTML = `<div class="stats eco-stats">`
        + `<div class="stat"><b class="au-num">¥${(Number(summary.gmv_cents || 0) / 100).toFixed(2)}</b>已支付成交额 · ${num(summary.orders || 0)} 笔</div>`
        + `<div class="stat"><b class="au-num">${num(summary.pending_review || 0)}</b>待审核作品</div>`
        + `<div class="stat"><b class="au-num">${num(summary.active_listings || 0)}</b>当前可售</div>`
        + `<div class="stat"><b class="au-num">${num(summary.flagged_runs || 0)}</b>异常对局</div></div>`
        + panelTable('作品审核队列', pending, [
          [r => `<b>${esc(r.title)}</b><br><span class="code">${esc(r.kind)} · v${esc(r.version)}</span>`, '作品'],
          [r => esc(r.creator_name || r.creator_id || '—'), '创作者'],
          [r => `¥${(Number(r.price_cents || 0) / 100).toFixed(2)}`, '价格'],
          [r => esc((r.summary || '').slice(0, 80)), '摘要'],
          [r => `<span class="pill">${esc(r.status)}</span>`, '状态'],
        ], r => `<button type="button" data-eco-review="approve" data-eco-id="${esc(r.id)}">通过</button> <button type="button" class="danger" data-eco-review="reject" data-eco-id="${esc(r.id)}">驳回</button>`, '没有待审核作品。')
        + panelTable('创作者结算', payoutRows, [
          [r => esc(r.display_name || '—'), '创作者'],
          [r => num(r.orders || 0), '已支付订单'],
          [r => `¥${(Number(r.gross_cents || 0) / 100).toFixed(2)}`, '成交额'],
          [r => `${num(r.commission_bps || 0) / 100}%`, '平台服务费'],
          [r => `¥${(Number(r.net_cents || 0) / 100).toFixed(2)}`, '创作者应收'],
          [r => `T+${num(r.settlement_days || 0)}`, '结算周期'],
        ], null, '暂无已支付订单。')
        + panelTable('异常对局', flagged, [
          [r => `${esc(r.map)} · ${esc(r.tier)}`, '地图'],
          [r => `<span class="code">${esc(r.user_id)}</span>`, '用户'],
          [r => `${num(r.kills)} / ${num(r.headshots)} / ${num(r.loot_value)} / ${num(r.duration_seconds)}s`, '击杀 / 爆头 / 战利品 / 时长'],
          [r => `${num(r.integrity_score)} · ${num(r.points_awarded)} 积分`, '完整度 / 收益'],
          [r => (r.flags || []).map(esc).join('、') || '—', '标记'],
        ], null, '暂无异常对局。');
      bindButtons('[data-eco-review]', async (el) => {
        const decision = el.dataset.ecoReview;
        const reason = decision === 'reject' ? (prompt('驳回原因（会写入审核记录）') || '不符合上架规则') : '';
        el.disabled = true;
        try {
          await api(`/api/eco/admin/listings/${encodeURIComponent(el.dataset.ecoId)}/review`, {method:'POST', json:{decision, reason}});
          toast(decision === 'approve' ? '已通过' : '已驳回');
          await render('eco');
        } catch (error) {
          el.disabled = false;
          toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true);
        }
      });
      $('eco-refresh')?.addEventListener('click', () => render('eco'));
      $('[data-open-view="economy"]')?.addEventListener('click', () => render('economy'));
    },
    async mcpdev() {
      const statuses = [{value:'pending',label:'待审核'},{value:'approved',label:'已批准'},{value:'rejected',label:'已拒绝'},{value:'',label:'全部'}];
      $('view-actions').innerHTML = `<div class="mcp-toolbar">
        <div class="segmented" role="group" aria-label="按申请状态筛选">${statuses.map((item) => `<button type="button" data-mcp-status="${esc(item.value)}" class="${mcpStatus === item.value ? 'active' : ''}" aria-pressed="${mcpStatus === item.value}">${esc(item.label)}</button>`).join('')}</div>
        <div class="actions"><button type="button" class="quiet" id="mcp-refresh">刷新列表</button><span class="hint">最近提交的 100 条 · offset 0</span></div>
      </div>`;
      document.querySelectorAll('[data-mcp-status]').forEach((button) => {
        button.addEventListener('click', () => {
          const next = button.dataset.mcpStatus;
          if (next === mcpStatus) { loadMcpApplications(); return; }
          mcpStatus = next;
          render('mcpdev');
        });
      });
      $('mcp-refresh')?.addEventListener('click', async () => {
        const button = $('mcp-refresh');
        if (button) { button.disabled = true; button.textContent = '刷新中…'; }
        $('view-content')?.setAttribute('aria-busy', 'true');
        try { await loadMcpApplications(); }
        finally {
          $('view-content')?.removeAttribute('aria-busy');
          const currentButton = $('mcp-refresh');
          if (currentButton) { currentButton.disabled = false; currentButton.textContent = '刷新列表'; }
        }
      });
      await loadMcpApplications();
    },
    async admins() {
      const rows = await api('/api/admin/admin-users');
      const roleOptions = [{value:'operator',label:'operator（运营）'},{value:'reviewer',label:'reviewer（审核）'},{value:'owner',label:'owner（超管）'}];
      $('view-actions').innerHTML = form('admin-user-form', [
        {name:'username',label:'管理员账号',required:true,minlength:3,max:64},
        {name:'password',label:'初始口令（至少 12 位）',type:'password',required:true,minlength:12},
        {name:'role',label:'角色',type:'select',options:roleOptions,value:'operator'}
      ], '创建管理员并签发密钥') + '<div id="admin-key-result"></div>';
      $('view-content').innerHTML = panelTable('管理员账号', rows, [
        [r=>`<b>${esc(r.username)}</b><br><span class="code">${esc(r.id)}</span>`,'账号'],
        [r=>`<span class="pill ${r.role==='owner'?'ok':''}">${esc(r.role)}</span>`,'角色'],
        [r=>r.key_fingerprint?`<span class="code">${esc(r.key_fingerprint)}</span>`:'<span class="pill bad">未签发</span>','密钥指纹'],
        [r=>r.key_issued_at?msToDt(Date.parse(r.key_issued_at)):'—','首次签发'],
        [r=>r.key_rotated_at?msToDt(Date.parse(r.key_rotated_at)):'—','最近轮换'],
        [r=>r.disabled_at?'<span class="pill bad">已停用</span>':'<span class="pill ok">启用</span>','状态']
      ], r=>`<button data-rotate-admin="${esc(r.id)}">轮换密钥</button> <button data-reset-admin="${esc(r.id)}" class="quiet">重置口令</button> ${r.disabled_at?`<button data-enable-admin="${esc(r.id)}" class="quiet">启用</button>`:`<button data-disable-admin="${esc(r.id)}" class="danger">停用</button>`}`, '暂无管理员账号。', '管理员账号');
      const createForm = $('admin-user-form');
      if (createForm) createForm.addEventListener('submit', async (event) => {
        event.preventDefault();
        try {
          const d = dataOf(createForm);
          const result = await api('/api/admin/admin-users', {method:'POST', json:{username:d.username,password:d.password,role:d.role}});
          createForm.reset();
          await render('admins');
          showAdminKey(result);
          toast('管理员已创建；密钥文件已生成');
        } catch (error) {
          toast(UI.errorInfo ? UI.errorInfo(error).title : error.message, true);
        }
      });
      bindButtons('[data-rotate-admin]', async el => {
        if (!confirm('轮换后旧密钥立即失效，且该管理员所有会话会被吊销。继续？')) return;
        const result = await api(`/api/admin/admin-users/${encodeURIComponent(el.dataset.rotateAdmin)}/rotate-key`, {method:'POST'});
        await render('admins');
        showAdminKey(result);
      });
      bindButtons('[data-disable-admin]', async el => {
        if (!confirm('停用该管理员并吊销其全部会话？')) return;
        await api(`/api/admin/admin-users/${encodeURIComponent(el.dataset.disableAdmin)}/status`, {method:'POST',json:{disabled:true}});
        await render('admins');
      });
      bindButtons('[data-enable-admin]', async el => {
        await api(`/api/admin/admin-users/${encodeURIComponent(el.dataset.enableAdmin)}/status`, {method:'POST',json:{disabled:false}});
        await render('admins');
      });
      bindButtons('[data-reset-admin]', async el => {
        const password = prompt('输入新口令（至少 12 位；会吊销该管理员全部会话）');
        if (!password) return;
        await api(`/api/admin/admin-users/${encodeURIComponent(el.dataset.resetAdmin)}/password`, {method:'POST',json:{password}});
        toast('口令已重置');
      });
    },
    async audit() {
      const [site,mt]=await Promise.all([api('/api/admin/audit'),api('/api/admin/billing/audit')]);
      $('view-actions').innerHTML='<p class="panel hint">站点审计与商业后台审计分表展示；商业写入均带操作者、时间与前后值。</p>';
      $('view-content').innerHTML=panelTable('商业后台审计（mt_audit_log）',mt,[[r=>r.created_at_ms?msToDt(r.created_at_ms):'—','时间'],['action','动作'],['object_type','对象'],[r=>`<span class="code">${esc((r.object_id||'').slice(0,16))}</span>`,'对象 ID'],['actor_type','操作者类型'],[r=>clip(r.after_json||'—',true),'后值']],null,'暂无商业审计。充值、下单、改档后追加。')+panelTable('站点审计',site,[['at','时间'],['action','动作'],['target','目标'],['result','结果'],[r=>clip(r.detail||'—',true),'详情']],null,'暂无站点审计。管理操作后追加。');
    },
    async backup() {
      const [d,runs]=await Promise.all([api('/api/admin/backup/env-manifest'),api('/api/admin/backup/runs').catch(()=>({runs:[]}))]);
      const warn=d.missing_required.length?`<div class="panel error">缺少必须备份的键：${esc(d.missing_required.join('、'))}。请先在 .env 中补齐再打包。</div>`:'<div class="panel hint">必须备份的键均已写入 .env。</div>';
      const fmtSize=n=>n>=1048576?(n/1048576).toFixed(1)+' MB':(n/1024).toFixed(1)+' KB';
      $('view-actions').innerHTML=`<div class="panel hint">文件：<span class="code">${esc(d.env_file)}</span>｜存在：${d.exists?'是':'否'}｜键数：${esc(d.line_count)}｜<span class="code">${esc(d.key_names_sha256.slice(0,16))}…</span></div>`+warn+`<button type="button" id="backup-run-btn" class="quiet">立即执行全量备份（含下载资产）</button>`;
      $('view-content').innerHTML=panelTable('备份运行记录（每日 03:30 自动执行，保留最近 7 次）',runs.runs||[],[[r=>`<span class="code">${esc(r.name)}</span>`,'备份目录'],[r=>esc(r.created_at_utc||'—'),'时间（UTC）'],[r=>r.status==='ok'?'<span class="pill">ok</span>':`<span class="pill bad">${esc(r.status)}</span>`,'状态'],[r=>Object.entries(r.artifacts||{}).map(([k,v])=>`${esc(k)} ${fmtSize(v.size)}`).join('<br>')||'—','产物'],[r=>r.with_downloads?'含下载资产':'不含','范围']],null,'暂无备份记录。定时任务每日 03:30 执行，或点上方按钮手动触发。')+panelTable('备份键清单',d.items,[['key','键'],['category','分类'],[r=>r.required?'<span class="pill bad">必须</span>':'<span class="pill">可选</span>','要求'],[r=>yesNo(r.in_file),'在 .env'],[r=>yesNo(r.in_process),'进程生效'],['note','说明']])+'<div class="panel hint">'+d.notes.map(n=>esc(n)).join('<br>')+'</div>';
      const btn=$('backup-run-btn');
      if(btn) btn.addEventListener('click',async()=>{
        btn.disabled=true; btn.textContent='备份执行中…（最长 10 分钟）';
        try{const r=await api('/api/admin/backup/run',{method:'POST'});toast('备份完成：'+(r.backup_dir||''));render('backup');}
        catch(err){btn.disabled=false;btn.textContent='立即执行全量备份（含下载资产）';toast(err.message,true);}
      });
    },
    async deploy() {
      const sshForm = form('deploy-ssh-form', [
        {name:'host', label:'目标主机（IP 或域名）', required:true, placeholder:'203.0.113.10', spellcheck:false},
        {name:'port', label:'SSH 端口', type:'number', value:22, min:1, max:65535},
        {name:'username', label:'SSH 用户名', required:true, placeholder:'root', autocomplete:'off', spellcheck:false},
        {name:'password', label:'SSH 密码（与私钥二选一）', type:'password', autocomplete:'new-password'},
        {name:'private_key', label:'SSH 私钥（PEM，可选）', type:'textarea', wide:true, advanced:true, spellcheck:false},
        {name:'target_domain', label:'目标域名（写入 Nginx，可选）', advanced:true, placeholder:'marguerite.example.com', spellcheck:false}
      ], '预检目标环境');
      $('view-actions').innerHTML='<div class="panel hint">一键迁移部署：先预检目标机（SSH 连通、OS/内存/磁盘/端口/依赖），再执行完整部署（资产打包 → SFTP 上传 → 远程落位 → 冒烟验证）。SSH 凭据仅在内存中使用，不落盘、不回显。</div>';
      $('view-content').innerHTML=sshForm+'<div class="actions"><button type="button" id="deploy-run-btn" class="quiet">执行完整部署</button></div><div id="deploy-result"></div>';
      const readTarget=()=>{const d=dataOf($('deploy-ssh-form'));const payload={host:(d.host||'').trim(),port:Number(d.port||22),username:(d.username||'').trim()};if(d.password)payload.password=d.password;if(d.private_key&&d.private_key.trim())payload.private_key=d.private_key;if(d.target_domain&&d.target_domain.trim())payload.target_domain=d.target_domain.trim();return payload;};
      const box=$('deploy-result');
      const drawStatus=(s)=>{
        const steps=(s.steps||[]).map(st=>`<tr><td>${esc(st.at||'—')}</td><td>${esc(st.name)}</td><td>${st.status==='ok'?'<span class="pill">ok</span>':st.status==='failed'?'<span class="pill bad">failed</span>':`<span class="pill">${esc(st.status)}</span>`}</td><td>${esc(st.detail||'')}</td></tr>`).join('');
        const res=s.result?`<div class="panel ${s.result.status==='ok'?'hint':'error'}">${esc(s.result.message||'')}</div>`:(s.running?'<div class="panel hint" aria-busy="true">部署执行中…</div>':'');
        box.innerHTML=res+(steps?`<div class="table-wrap"><table class="data"><thead><tr><th>时间</th><th>步骤</th><th>状态</th><th>详情</th></tr></thead><tbody>${steps}</tbody></table></div>`:'');
      };
      const poll=async()=>{let s;for(let i=0;i<200;i++){s=await api('/api/admin/deploy/status');drawStatus(s);if(!s.running)break;await new Promise(r=>setTimeout(r,3000));}return s;};
      bind('deploy-ssh-form',async()=>{const payload=readTarget();const r=await api('/api/admin/deploy/preflight',{method:'POST',json:payload});
        const rows=Object.entries(r.checks||{}).map(([k,v])=>`<tr><td>${esc(k)}</td><td>${v.exit===0?'<span class="pill">ok</span>':`<span class="pill bad">exit ${esc(v.exit)}</span>`}</td><td><span class="code">${esc(v.value||'')}</span></td></tr>`).join('');
        box.innerHTML='<div class="panel hint">预检完成：'+esc(r.host)+':'+esc(r.port)+'。建议逐项确认：内存 ≥ 2G、磁盘 ≥ 10G、80/443/18800 端口未占用、python3/nginx/mysql/sudo 可用。</div>'+(rows?`<div class="table-wrap"><table class="data"><thead><tr><th>检查项</th><th>状态</th><th>结果</th></tr></thead><tbody>${rows}</tbody></table></div>`:'');
        return false;});
      const runBtn=$('deploy-run-btn');
      if(runBtn) runBtn.addEventListener('click',async()=>{
        runBtn.disabled=true;runBtn.textContent='部署执行中…';
        try{const payload=readTarget();const r=await api('/api/admin/deploy/run',{method:'POST',json:payload});toast('部署已启动（包体 '+(r.bundle_size||'?')+' 字节），正在跟踪进度…');await poll();}
        catch(err){toast(err.message,true);}
        finally{runBtn.disabled=false;runBtn.textContent='执行完整部署';}
      });
    },
    async ops() {
      const d=await api('/api/admin/ops/overview');
      const fmtMem=n=>{const v=Number(n);return isNaN(v)?'—':(v>=1048576?(v/1048576).toFixed(1)+' GB':(v/1024).toFixed(0)+' MB');};
      $('view-actions').innerHTML='<div class="panel hint">运维总览（'+esc(d.at)+'）｜负载：'+esc(d.loadavg)+'。服务操作仅限白名单（marguerite-site / marguerite-gateway / nginx），重启需二次确认。</div>';
      const svcRows=(d.services||[]).map(s=>`<tr><td>${esc(s.service)}</td><td>${s.active==='active'?'<span class="pill">active</span>':`<span class="pill bad">${esc(s.active)}</span>`}</td><td>${esc(s.since||'—')}</td><td><span class="code">${esc(s.main_pid||'—')}</span></td><td>${fmtMem(s.memory_bytes)}</td><td>${esc(s.restarts||'0')}</td><td><button type="button" class="quiet" data-svc-restart="${esc(s.service)}">重启</button></td></tr>`).join('');
      $('view-content').innerHTML=
        panelTable('服务状态（白名单）',d.services||[],[[r=>esc(r.service),'服务'],[r=>r.active==='active'?'<span class="pill">active</span>':`<span class="pill bad">${esc(r.active)}</span>`,'状态'],[r=>esc(r.since||'—'),'启动时间'],[r=>`<span class="code">${esc(r.main_pid||'—')}</span>`,'主进程'],[r=>fmtMem(r.memory_bytes),'内存'],[r=>esc(r.restarts||'0'),'重启次数']],null,'无服务数据。')
        +'<div class="panel hint">磁盘：<pre>'+esc((d.disk||[]).join(String.fromCharCode(10)))+'</pre>内存：<pre>'+esc((d.memory||[]).join(String.fromCharCode(10)))+'</pre>端口监听：<pre>'+esc((d.ports||[]).join(String.fromCharCode(10)))+'</pre></div>'
        +'<div class="actions"><button type="button" id="ops-backup-btn" class="quiet">手动触发全量备份</button><button type="button" id="ops-migrate-btn" class="quiet">检查 MySQL 迁移状态</button></div><div id="ops-result"></div>';
      const box=$('ops-result');
      document.querySelectorAll('[data-svc-restart]').forEach(btn=>btn.addEventListener('click',async()=>{
        const svc=btn.dataset.svcRestart;
        if(!confirm('确认重启服务 '+svc+'？期间该服务会短暂不可用。'))return;
        btn.disabled=true;btn.textContent='重启中…';
        try{await api('/api/admin/ops/service',{method:'POST',json:{service:svc,action:'restart',confirm:true}});toast(svc+' 已重启');await render('ops');}
        catch(err){btn.disabled=false;btn.textContent='重启';toast(err.message,true);}
      }));
      const backupBtn=$('ops-backup-btn');
      if(backupBtn)backupBtn.addEventListener('click',async()=>{
        if(!confirm('确认立即执行全量备份（含下载资产，最长 10 分钟）？'))return;
        backupBtn.disabled=true;backupBtn.textContent='备份执行中…';
        try{const r=await api('/api/admin/ops/backup',{method:'POST'});toast('备份完成');box.innerHTML='<div class="panel hint">备份完成。输出尾部：<pre>'+esc(r.output_tail||'')+'</pre></div>';}
        catch(err){toast(err.message,true);}
        finally{backupBtn.disabled=false;backupBtn.textContent='手动触发全量备份';}
      });
      const migBtn=$('ops-migrate-btn');
      if(migBtn)migBtn.addEventListener('click',async()=>{
        migBtn.disabled=true;migBtn.textContent='检查中…';
        try{const r=await api('/api/admin/ops/migrate-status');box.innerHTML='<div class="panel hint">当前数据库后端：<b>'+esc(r.current_backend)+'</b>｜MySQL 连通：'+(r.mysql_ping==='ok'?'<span class="pill">ok</span>':'<span class="pill bad">failed</span>')+'（'+esc(r.at)+'）</div><div class="panel hint">校验日志尾部（/tmp/verify_final4.log）：<pre>'+esc(r.verify_log_tail||'')+'</pre></div>';}
        catch(err){toast(err.message,true);}
        finally{migBtn.disabled=false;migBtn.textContent='检查 MySQL 迁移状态';}
      });
    },
    async github() {
      const d=await api('/api/admin/github/config').catch(()=>({configured:false}));
      const cfgForm=form('gh-config-form',[
        {name:'app_id',label:'App ID（数字）',required:true,value:d.app_id||'',spellcheck:false},
        {name:'app_slug',label:'App Slug（如 marguerite）',value:d.app_slug||'',spellcheck:false},
        {name:'client_id',label:'Client ID（Iv1. 开头）',required:true,value:d.client_id||'',spellcheck:false},
        {name:'client_secret',label:'Client Secret'+(d.has_client_secret?'（已配置，留空保持不变）':''),type:'password',autocomplete:'new-password'},
        {name:'webhook_secret',label:'Webhook Secret'+(d.has_webhook_secret?'（已配置，留空保持不变）':''),type:'password',autocomplete:'new-password'},
        {name:'private_key_pem',label:'私钥 PEM（可选，App 认证用）',type:'textarea',wide:true,advanced:true,spellcheck:false}
      ],'保存 GitHub App 配置');
      $('view-actions').innerHTML='<div class="panel hint">GitHub App 集成：密钥 AESGCM 加密落库，不回显明文。Webhook URL：<span class="code">'+location.origin+'/api/github/webhook</span>｜OAuth 回调：<span class="code">'+location.origin+'/api/github/oauth/callback</span></div>';
      $('view-content').innerHTML=cfgForm+'<div id="gh-result"></div>';
      const box=$('gh-result');
      bind('gh-config-form',async f=>{const data=dataOf(f);const payload={app_id:data.app_id,app_slug:data.app_slug||'',client_id:data.client_id};if(data.client_secret)payload.client_secret=data.client_secret;if(data.webhook_secret)payload.webhook_secret=data.webhook_secret;if(data.private_key_pem&&data.private_key_pem.trim())payload.private_key_pem=data.private_key_pem;else if(!data.client_secret||!data.webhook_secret){if(!data.client_secret&&!data.webhook_secret&&!data.private_key_pem){toast('未填写任何新密钥，仅更新非密钥字段');}}await api('/api/admin/github/config',{method:'PUT',json:payload});return '配置已保存';});
      const refresh=async()=>{try{const [ev,inst]=await Promise.all([api('/api/admin/github/events?limit=30'),api('/api/admin/github/installations')]);
        const evRows=(ev.events||[]).map(e=>`<tr><td>${esc(e.received_at||'—')}</td><td>${esc(e.event)}</td><td>${esc(e.action||'—')}</td><td>${e.verified?'<span class="pill">verified</span>':'<span class="pill bad">unverified</span>'}</td><td><span class="code">${esc((e.delivery_id||'').slice(0,8))}</span></td></tr>`).join('');
        const instRows=(inst.installations||[]).map(i=>`<tr><td>${esc(i.account_login||'—')}</td><td>${esc(i.account_type||'—')}</td><td>${esc(i.repository_selection||'—')}</td><td>${i.status==='active'?'<span class="pill">active</span>':`<span class="pill bad">${esc(i.status)}</span>`}</td><td>${esc(i.updated_at||'—')}</td></tr>`).join('');
        box.innerHTML=panelTable('Webhook 事件（最近 30 条）',ev.events||[],[[r=>esc(r.received_at||'—'),'时间'],[r=>esc(r.event),'事件'],[r=>esc(r.action||'—'),'动作'],[r=>r.verified?'<span class="pill">verified</span>':'<span class="pill bad">unverified</span>','验签'],[r=>`<span class="code">${esc((r.delivery_id||'').slice(0,8))}</span>`,'Delivery']],null,'暂无事件。GitHub App 安装并触发 webhook 后出现。')+panelTable('安装列表',inst.installations||[],[[r=>esc(r.account_login||'—'),'账号'],[r=>esc(r.account_type||'—'),'类型'],[r=>esc(r.repository_selection||'—'),'仓库范围'],[r=>r.status==='active'?'<span class="pill">active</span>':`<span class="pill bad">${esc(r.status)}</span>`,'状态'],[r=>esc(r.updated_at||'—'),'更新时间']],null,'暂无安装。');
      }catch(err){box.innerHTML='<div class="panel hint">事件与安装数据加载失败：'+esc(err.message)+'</div>';}};
      await refresh();
    },
    async emailtpl() {
      const rows=await api('/api/admin/email/templates');
      const pick=()=>rows.find(r=>r.kind===($('tpl-kind')?$('tpl-kind').value:''))||rows[0];
      $('view-actions').innerHTML=`<label class="panel">选择模板<select id="tpl-kind">${rows.map(r=>`<option value="${esc(r.kind)}">${esc(r.kind)}</option>`).join('')}</select></label><div id="tpl-form-slot"></div><div id="tpl-preview" class="panel hint">保存或预览后显示渲染结果。</div>`;
      const draw=t=>{
        $('tpl-form-slot').innerHTML=form('tpl-form',[{name:'subject',label:'主题',required:true,value:t.subject},{name:'body',label:'正文（保留占位符）',type:'textarea',wide:true,value:t.body,hint:`必需变量：${t.variables.required.join('、')||'无'}；可选：${t.variables.optional.join('、')||'无'}`}],'保存模板')+form('tpl-preview-form',[{name:'data',label:'预览变量 JSON',type:'textarea',wide:true,value:'{}'}],'预览渲染');
        bind('tpl-form',async f=>{const d=dataOf(f);await api(`/api/admin/email/templates/${encodeURIComponent(t.kind)}`,{method:'PUT',json:{subject:d.subject,body:d.body}});});
        $('tpl-preview-form').addEventListener('submit',async e=>{e.preventDefault();let data;try{data=JSON.parse(new FormData(e.target).get('data')||'{}');}catch(_err){toast('预览变量不是合法 JSON',true);return;}try{const r=await api(`/api/admin/email/templates/${encodeURIComponent(t.kind)}/preview`,{method:'POST',json:{data}});$('tpl-preview').innerHTML=`<b>${esc(r.subject)}</b><div class="hint">品牌 HTML 预览（沙箱渲染，不执行脚本）</div><iframe sandbox style="width:100%;height:680px;border:1px solid var(--line,#2a3442);border-radius:10px;background:#F3F6FB" srcdoc="${esc(r.html||'')}"></iframe><details class="hint"><summary>纯文本回退</summary><pre>${esc(r.body)}</pre></details><p class="hint">来源：${esc(t.source)}（default 内置 / custom 已覆盖）</p>`;}catch(err){toast(err.message,true);}});
      };
      draw(pick());
      $('tpl-kind').addEventListener('change',()=>draw(pick()));
      $('view-content').innerHTML='<p class="hint">保存只影响之后发出的邮件；主题或正文缺必需变量时后端返回 422（EMAIL_TEMPLATE_VARIABLE_INVALID）。</p>';
    },
    async security() {
      $('view-actions').innerHTML=`<div class='panel'>安防指挥台 · 只读聚合本地审计数据与守护模型，不执行扫描、不启用主动响应、不回显任何密钥。</div><div class='actions'><button type='button' id='sec-refresh-btn' class='quiet'>刷新态势</button></div>`;
      const box=$('view-content');
      const tbl=(rows,heads)=>{
        if(!rows||!rows.length)return `<p class='hint'>暂无数据。</p>`;
        return `<table><thead><tr>${heads.map(h=>`<th>${esc(h)}</th>`).join('')}</tr></thead><tbody>${rows.map(r=>`<tr>${r.map(c=>`<td>${esc(String(c==null?'':c))}</td>`).join('')}</tr>`).join('')}</tbody></table>`;
      };
      const draw=async()=>{
        box.innerHTML=`<p class='hint'>正在加载安防态势…</p>`;
        try{
          const [ov,rb,soc,ag]=await Promise.all([
            api('/api/admin/security-console/overview'),
            api('/api/admin/security-console/runbooks'),
            api('/api/admin/security-console/soc-rules'),
            api('/api/admin/security-console/agents')
          ]);
          const t=ov.tables||[];
          const totalRows=t.reduce((s,x)=>s+(x.total||0),0);
          const actRows=Object.entries(ov.action_distribution||{}).sort((a,b)=>b[1]-a[1]);
          const capRows=Object.entries(ov.capabilities||{});
          const ipRows=(ov.risk_ips||[]).map(x=>[x.ip,x.hits,x.last_at]);
          const rbRows=(rb.runbooks||[]).map(x=>[x.crisis_id,x.name,x.first_action,x.commander,x.escalation_condition,Array.isArray(x.first_checks)?x.first_checks.join(' / '):x.first_checks]);
          const agRows=(ag.agents||[]).map(x=>[x.id,x.name,x.duty,x.highest_risk_action,x.status]);
          const bp=soc.backup_policy||{};
          box.innerHTML=`
            <div class='panel'><b>态势总览</b>｜时间：${esc(ov.at||'')}｜窗口：${esc(String(ov.window_hours||24))}h｜24h 拒绝/锁定：${esc(String(ov.denied_24h||0))}｜审计表累计：${esc(String(totalRows))} 行</div>
            <h3>审计表规模</h3>${tbl(t.map(x=>[x.table,x.total,x.recent_24h,x.status]),['表','累计','24h 增量','状态'])}
            <h3>管理面动作分布</h3>${tbl(actRows,['动作','次数'])}
            <h3>风险 IP Top10（拒绝/锁定/阻断）</h3>${tbl(ipRows,['IP','命中','最近时间'])}
            <h3>能力边界（诚实标注）</h3>${tbl(capRows,['能力','状态'])}
            <h3>危机运行手册（${esc(String(rb.total||0))} 页）</h3>${tbl(rbRows,['编号','危机','首要动作','指挥官','升级条件','首查三要点'])}
            <h3>SOC 规则姿态</h3><div class='panel'>默认模式：${esc(soc.default_mode||'')}｜模式：${esc((soc.modes||[]).join(' / '))}｜告警分级：${esc((soc.severities||[]).join(' / '))}｜升级：${esc(String(soc.escalation_minutes||0))} 分钟｜主动响应：${soc.active_response?'开启':'关闭'}<br>转 ENFORCE 条件：${esc(soc.enforce_policy||'')}<br>备份策略 3-2-1-1-0：${esc(String(bp.copies||0))} 份 / ${esc(String(bp.media_kinds||0))} 介质 / 异地 ${esc(String(bp.offsite_copies||0))} / 离线 ${esc(String(bp.offline_copies||0))} / 允许错误 ${esc(String(bp.max_errors||0))}<br>${esc(soc.note||'')}</div>
            <h3>智能体名册（${esc(String(ag.total||0))} 名，动态状态：${esc(ag.dynamic_status||'未接通')}）</h3>${tbl(agRows,['ID','名称','职责','最高风险动作','动态状态'])}`;
        }catch(err){box.innerHTML=`<p class='hint'>安防数据加载失败：${esc(err.message||'未知错误')}</p>`;}
      };
      const btn=$('sec-refresh-btn');
      if(btn)btn.addEventListener('click',draw);
      await draw();
    },

    async receipt() {
      const box = $('view-content');
      $('view-actions').innerHTML = `<div class='panel'>收款核验风控 · 同域嵌入，已用当前控制台会话授权（服务端把 Cookie 回抛给 /api/admin/session 校验）。</div>`+
        `<div class='actions'><a class='quiet' href='/receipt/admin' target='_blank' rel='noopener'>新窗口打开</a>`+
        `<a class='quiet' href='/receipt/' target='_blank' rel='noopener'>下单控制台</a></div>`;
      box.innerHTML = `<iframe title='收款核验风控' src='/receipt/admin?embed=1' `+
        `style='width:100%;height:calc(100vh - 230px);min-height:620px;border:1px solid var(--line,#2a3442);border-radius:12px;background:#060b14'></iframe>`+
        `<p class='hint'>若框内提示“没有权限”，说明当前会话未通过两因子验证或缺少 CSRF；回控制台登录一次即可，不影响其它视图。</p>`;
    }
  };

  /* ------------------------------------------------------------ 导航 / 主题 / 命令面板 */
  const paletteViews = NAV_GROUPS.flatMap((group) => group.items.filter((item) => typeof item === 'string').map((key) => ({
    key, group: group.label, title: views[key]?.title || key, description: views[key]?.description || ''
  })));

  function buildNav() {
    $('nav').innerHTML = NAV_GROUPS.map((group) => {
      // items 既可以是本页视图的 key，也可以是 {label, href} 的外链（如收款核验风控台）
      const items = group.items.filter((item) => (typeof item === 'string' ? item !== 'admins' || adminRole === 'owner' : true));
      if (!items.length) return '';
      const link = (item) => typeof item === 'string'
        ? `<button type="button" data-view="${esc(item)}" title="${esc(views[item]?.title || item)}">${icon(item)}<span>${esc(views[item]?.title || item)}</span></button>`
        : `<a class="rail__ext" href="${esc(item.href)}" target="_blank" rel="noopener" title="${esc(item.label)}">${icon(item.icon || 'security')}<span>${esc(item.label)}</span></a>`;
      return `
      <div class="rail__group">
        <p class="rail__group-label">${esc(group.label)}</p>
        ${items.map(link).join('')}
      </div>`;
    }).join('');
    $('nav').onclick = (event) => {
      const button = event.target.closest('button[data-view]');
      if (button) render(button.dataset.view);
    };
  }

  function syncThemeLabel() {
    const dark = document.documentElement.dataset.theme === 'dark';
    $('theme-toggle')?.setAttribute('aria-label', dark ? '切换到浅色' : '切换到深色');
    $('theme-toggle')?.setAttribute('title', dark ? '切换到浅色' : '切换到深色');
  }

  function drawPalette(query = '') {
    const normalized = query.trim().toLowerCase();
    paletteMatches = paletteViews.filter((item) => (item.key !== 'admins' || adminRole === 'owner') && (!normalized
      || item.title.toLowerCase().includes(normalized)
      || item.description.toLowerCase().includes(normalized)
      || item.group.toLowerCase().includes(normalized)
      || item.key.includes(normalized)));
    if (!paletteMatches.length) {
      $('palette-list').innerHTML = '<div class="palette__empty">没有匹配的功能。换一个关键词，或按 Esc 关闭。</div>';
      paletteIndex = 0;
      return;
    }
    if (paletteIndex >= paletteMatches.length) paletteIndex = 0;
    $('palette-list').innerHTML = paletteMatches.map((item, index) => `
      <button class="palette__item ${index === paletteIndex ? 'active' : ''}" type="button" role="option" aria-selected="${index === paletteIndex}" data-palette-view="${esc(item.key)}">
        ${icon(item.key)}<b>${esc(item.title)}</b><small>${esc(item.group)}</small>
      </button>`).join('');
    $('palette-list').querySelectorAll('[data-palette-view]').forEach((button) => {
      button.addEventListener('click', () => { closePalette(); render(button.dataset.paletteView); });
    });
  }

  function openPalette() {
    const palette = $('palette');
    if (!palette || !palette.hidden) return;
    palette.hidden = false;
    paletteIndex = 0;
    $('palette-input').value = '';
    drawPalette('');
    $('palette-input').focus();
  }

  function closePalette() {
    const palette = $('palette');
    if (palette) palette.hidden = true;
  }

  function setSessionMeta(result) {
    csrf = result?.csrf_token || '';
    const role = result?.admin_role || 'viewer';
    adminRole = role;
    $('rail-role').textContent = role;
    $('session-badge').innerHTML = `<i aria-hidden="true"></i>Session · ${esc(role)}`;
    buildNav();
  }

  function requestedView() {
    try {
      const key = new URLSearchParams(location.search).get('view');
      return key && views[key] ? key : 'overview';
    } catch (_err) { return 'overview'; }
  }

  function enterAdmin(result) {
    setSessionMeta(result);
    $('login-view').hidden = true;
    $('admin-view').hidden = false;
    return render(requestedView());
  }

  buildNav();
  syncThemeLabel();

  $('theme-toggle')?.addEventListener('click', () => {
    const next = document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark';
    document.documentElement.dataset.theme = next;
    try { localStorage.setItem('mg.site.theme', next); } catch (_err) { /* 本地偏好不可写时忽略 */ }
    syncThemeLabel();
  });

  $('palette-open')?.addEventListener('click', openPalette);
  $('palette-input')?.addEventListener('input', (event) => {
    paletteIndex = 0;
    drawPalette(event.target.value);
  });
  $('palette-input')?.addEventListener('keydown', (event) => {
    if (event.key === 'Tab') {
      const nodes = [...$('palette').querySelectorAll('input, button')].filter((node) => !node.disabled);
      if (!nodes.length) return;
      const index = nodes.indexOf(document.activeElement);
      const next = event.shiftKey ? (index <= 0 ? nodes.length - 1 : index - 1) : (index === nodes.length - 1 ? 0 : index + 1);
      event.preventDefault();
      nodes[next].focus();
      return;
    }
    if (!paletteMatches.length) return;
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault();
      paletteIndex = (paletteIndex + (event.key === 'ArrowDown' ? 1 : -1) + paletteMatches.length) % paletteMatches.length;
      drawPalette($('palette-input').value);
      $('palette-input').focus();
    }
    if (event.key === 'Enter') {
      event.preventDefault();
      const target = paletteMatches[paletteIndex];
      if (target) { closePalette(); render(target.key); }
    }
  });
  document.querySelector('[data-palette-close]')?.addEventListener('click', closePalette);
  document.addEventListener('keydown', (event) => {
    if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
      event.preventDefault();
      openPalette();
    }
    if (event.key === 'Escape' && !$('palette').hidden) closePalette();
  });

  $('login-form').addEventListener('submit', async (event) => {
    event.preventDefault();
    $('login-error').textContent = '';
    const button = $('login-form').querySelector('button[type="submit"]');
    button.disabled = true;
    try {
      const result = await api('/api/admin/login', { method: 'POST', json: { password: $('password').value } });
      await enterAdmin(result);
    } catch (err) {
      const info = UI.errorInfo ? UI.errorInfo(err) : { title: err.message };
      $('login-error').textContent = info.title + (info.hint ? ` ${info.hint}` : '');
    } finally {
      button.disabled = false;
    }
  });

  const signOut = async () => {
    try { await api('/api/admin/logout', { method: 'POST' }); } finally { location.reload(); }
  };
  $('logout').addEventListener('click', signOut);
  $('logout-top')?.addEventListener('click', signOut);

  api('/api/admin/session')
    .then((result) => enterAdmin(result))
    .catch(() => { window.location.replace('/admin/login'); });
})();
