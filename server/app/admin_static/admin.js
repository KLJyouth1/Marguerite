(() => {
  'use strict';
  let csrf = '';
  let current = 'campaigns';
  let editingCampaign = null;
  const $ = (id) => document.getElementById(id);
  const views = {
    campaigns: {title:'活动管理', description:'服务端可写副本同步到 data/campaigns.json；公开接口只返回窗口内且页面、受众匹配的活动。', empty:'暂无活动。使用上方表单创建第一条活动。', fields:[['id / title','唯一标识与展示标题'],['start / end','ISO8601 +08:00，且 end > start'],['scope','individual / organization / all'],['visible_pages','官网页面白名单内的路径数组']], operations:'新建、编辑、删除；列表为空时展示空态。'},
    tiers: {title:'授权四档', description:'维护官网四档展示与可激活状态；吊销档位后，新激活与在线续期会被拒绝，已签发凭证仅以 exp 判断离线有效期。', empty:'授权档位为空；请检查 db/seed.sql 初始化结果。', fields:[['name / price','展示名称与 CNY 展示价；企业价可为 null'],['scope','适用受众'],['features / note','签名能力载荷与所有者确认备注']], operations:'选择档位并编辑保存；可吊销档位，操作写入审计。'},
    users: {title:'用户与授权', description:'授权用户与后台管理员分表分权；创建用户、调整四档授权、吊销授权均调用真实接口并写审计。', empty:'暂无授权用户。使用上方表单创建账号并分配档位。', fields:[['email / password','授权账号与登录口令，不进入管理员表'],['tier_id','四档授权之一，与 admin_role 无关'],['license_status','active / revoked']], operations:'创建用户、改档、吊销；账号口令可激活并获取签名 entitlement。'},
    assets: {title:'资产上传与审核', description:'上传默认 public 且进入 pending；审核后仍按 visibility 逐请求校验 entitlement。下载前再次核对磁盘 SHA256。', empty:'暂无资产。上传真实 bundle 后会出现在审核队列。', fields:[['file','≤200 MiB，.marguerite-bundle / .zip'],['metadata','id、kind、license、min_kernel、name、version、description'],['status / visibility','审核状态与 public / private / organization']], operations:'上传、批准、拒绝、设置可见性；私有读取与下载分别要求对应 feature key。'},
    stats: {title:'下载与统计', description:'计数直接来自 SQLite，不使用估算；IP 与 User-Agent 只保存加盐摘要。', empty:'暂无下载记录。资产公开下载后，这里会出现真实记录。', fields:[['assets_total','全部资产记录数'],['downloads_total','通过哈希校验的下载次数'],['campaigns_active','当前时间窗口内活动数']], operations:'查看汇总与最近 200 条下载。'},
    email: {title:'邮件配置与发送记录', description:'SMTP 未配置时发送返回 SMTP_NOT_CONFIGURED；营销邮件仅发给当前已同意收件人并带退订链接。', empty:'暂无发送记录。每次成功、未配置或失败都会追加记录。', fields:[['host / port / TLS','SMTP 连接参数'],['username / password','账号与仅写入 .env 的密码'],['from / reply_to','发件人与回信地址'],['type','注册验证、审核通知、邀请码、营销']], operations:'保存配置、发送邮件、查看结果与失败原因。'},
    payment: {title:'站点与支付', description:'站点基址可空并立即生效；空值按当前访问地址推导。微信支付仍仅保存参数，不创建真实交易。', empty:'尚未配置支付参数；这是预留页，不代表支付已开通。', fields:[['site_base_url','可空；支持 IP、端口与路径前缀；订单和邮件保存创建时快照'],['mchid / appid','商户号与应用 ID'],['APIv3 key / cert','密钥只写 .env；证书路径与序列号'],['notify_url','回调 URL']], operations:'保存站点基址或支付预留参数；无真实支付成功按钮。'},
    applications: {title:'申请、邀请码与试用', description:'状态机：pending → approved/rejected；审核通过按所选档位生成一次性邀请码，可用于授权激活；试用记录与正式授权分开。', empty:'暂无申请。公开申请入口提交后会出现在这里。', fields:[['application','邮箱、理由、状态、审核备注与通知'],['invite','一次性、7 天有效、可吊销、绑定四档之一'],['trial','兑换后 14 天展示试用记录，不代替正式授权']], operations:'选档审核、发送审核/邀请通知、吊销未使用邀请码、查看试用状态。'},
    audit: {title:'审计日志', description:'记录管理操作时间、动作、目标、结果与非敏感详情。', empty:'暂无审计记录。执行管理操作后会追加记录。', fields:[['at / action','时间与动作'],['target / result','目标与结果'],['detail','JSON 详情，不记录密钥明文']], operations:'查看最近 200 条；不提供篡改或删除。'}
  };

  function toast(message, error=false) {
    const el = $('toast'); el.textContent = message; el.style.background = error ? '#8c342f' : '#15251c'; el.classList.add('show');
    setTimeout(() => el.classList.remove('show'), 3200);
  }
  async function api(path, options={}) {
    const opts = {...options, headers:{...(options.headers||{})}};
    if (options.method && !['GET','HEAD'].includes(options.method.toUpperCase()) && csrf) opts.headers['X-Admin-CSRF'] = csrf;
    if (options.json !== undefined) { opts.headers['Content-Type']='application/json'; opts.body=JSON.stringify(options.json); delete opts.json; }
    const requestPath = path.startsWith('/api/') ? new URL(`../${path.slice(1)}`, document.baseURI).pathname : path;
    const response = await fetch(requestPath, opts);
    const type = response.headers.get('content-type') || '';
    const body = type.includes('json') ? await response.json() : await response.text();
    if (!response.ok) throw new Error(body.error || body.code || `HTTP ${response.status}`);
    return body;
  }
  function empty(text) { return `<div class="empty">${text}</div>`; }
  function table(rows, columns, actions) {
    if (!rows.length) return empty(views[current].empty);
    const head = columns.map(c=>`<th>${c[1]}</th>`).join('') + (actions?'<th>操作</th>':'');
    const body = rows.map(row=>`<tr>${columns.map(c=>`<td>${typeof c[0]==='function'?c[0](row):(row[c[0]]??'')}</td>`).join('')}${actions?`<td>${actions(row)}</td>`:''}</tr>`).join('');
    return `<div class="table-wrap"><table class="data"><thead><tr>${head}</tr></thead><tbody>${body}</tbody></table></div>`;
  }
  function form(id, fields, submitLabel) {
    return `<form id="${id}" class="panel"><div class="form-grid">${fields.map(f=>`<label class="${f.wide?'wide':''}">${f.label}${f.type==='select'?`<select name="${f.name}">${f.options.map(o=>`<option value="${o}">${o}</option>`).join('')}</select>`:f.type==='textarea'?`<textarea name="${f.name}" ${f.required?'required':''}>${f.value||''}</textarea>`:`<input name="${f.name}" type="${f.type||'text'}" value="${f.value??''}" ${f.required?'required':''} ${f.step?`step="${f.step}"`:''}>`}</label>`).join('')}</div><div class="actions"><button type="submit">${submitLabel}</button></div></form>`;
  }
  function dataOf(formEl) { return Object.fromEntries(new FormData(formEl).entries()); }
  function bind(id, handler) { const el=$(id); if(el) el.addEventListener('submit', async e=>{e.preventDefault();try{await handler(e.target);await render(current);toast('操作成功');}catch(err){toast(err.message,true);}}); }
  function bindButtons(selector, handler) { document.querySelectorAll(selector).forEach(el=>el.addEventListener('click',()=>handler(el).catch(err=>toast(err.message,true)))); }
  function renderFields(view) {
    $('view-fields').innerHTML = `<details class="panel"><summary>字段表与可用操作</summary><table class="schema"><tbody>${view.fields.map(f=>`<tr><th>${f[0]}</th><td>${f[1]}</td></tr>`).join('')}<tr><th>可用操作</th><td>${view.operations}</td></tr><tr><th>空态文案</th><td>${view.empty}</td></tr></tbody></table></details>`;
  }
  async function render(name) {
    current=name; const view=views[name]; $('view-title').textContent=view.title; $('view-description').textContent=view.description; renderFields(view);
    document.querySelectorAll('nav button').forEach(b=>b.classList.toggle('active',b.dataset.view===name));
    $('view-actions').innerHTML=''; $('view-content').innerHTML='<p>读取中…</p>';
    try { await renderers[name](); } catch(err) { $('view-content').innerHTML=empty(err.message); }
  }

  const renderers = {
    async campaigns() {
      const rows=await api('/api/admin/campaigns'); const c=editingCampaign;
      $('view-actions').innerHTML=form('campaign-form',[
        {name:'id',label:'ID',required:true,value:c?.id||''},{name:'title',label:'标题',required:true,value:c?.title||''},
        {name:'scope',label:'受众',type:'select',options:['all','individual','organization'],value:c?.scope},
        {name:'start',label:'开始 (+08:00)',required:true,value:c?.start||'2026-11-01T00:00:00+08:00'},
        {name:'end',label:'结束 (+08:00)',required:true,value:c?.end||'2026-12-31T23:59:59+08:00'},
        {name:'visible_pages',label:'页面（逗号分隔）',required:true,value:(c?.visible_pages||['/index.html']).join(',')},
        {name:'note',label:'备注',type:'textarea',wide:true,value:c?.note||''}
      ],c?'保存活动':'创建活动');
      $('view-content').innerHTML=table(rows,[['id','ID'],['title','标题'],['start','开始'],['end','结束'],['scope','受众'],[r=>(r.visible_pages||[]).join('<br>'),'页面']],r=>`<button data-edit="${r.id}" class="quiet">编辑</button> <button data-delete="${r.id}" class="danger">删除</button>`);
      bind('campaign-form',async f=>{const d=dataOf(f);d.visible_pages=d.visible_pages.split(',').map(x=>x.trim()).filter(Boolean);delete d.page;if(editingCampaign){await api(`/api/admin/campaigns/${editingCampaign.id}`,{method:'PUT',json:d});}else{await api('/api/admin/campaigns',{method:'POST',json:d});}editingCampaign=null;});
      bindButtons('[data-edit]',async el=>{editingCampaign=rows.find(r=>r.id===el.dataset.edit);await render('campaigns');});
      bindButtons('[data-delete]',async el=>{if(confirm(`删除活动 ${el.dataset.delete}？`)){await api(`/api/admin/campaigns/${el.dataset.delete}`,{method:'DELETE'});await render('campaigns');}});
    },
    async tiers() {
      const rows=await api('/api/license-tiers'); const selected=rows[0];
      $('view-actions').innerHTML=`<label class="panel">编辑档位<select id="tier-select">${rows.map(r=>`<option value="${r.id}">${r.id} · ${r.name}</option>`).join('')}</select></label><div id="tier-form-slot"></div>`;
      const draw=t=>{$('tier-form-slot').innerHTML=form('tier-form',[{name:'name',label:'名称',required:true,value:t.name},{name:'price',label:'价格 CNY（留空为待定）',type:'number',step:'0.01',value:t.price??''},{name:'scope',label:'受众',type:'select',options:['individual','organization','all']},{name:'min_members',label:'最少自然人成员数',type:'number',value:t.min_members??''},{name:'max_members',label:'最多自然人成员数（≤20 含）',type:'number',value:t.max_members??''},{name:'features',label:'能力（逗号分隔）',wide:true,value:t.features.join(',')},{name:'note',label:'备注',type:'textarea',wide:true,value:t.note}], '保存授权展示');
        bind('tier-form',async f=>{const d=dataOf(f);d.price=d.price===''?null:Number(d.price);d.currency='CNY';d.min_members=d.min_members===''?null:Number(d.min_members);d.max_members=d.max_members===''?null:Number(d.max_members);d.features=d.features.split(',').map(x=>x.trim()).filter(Boolean);await api(`/api/admin/license-tiers/${t.id}`,{method:'PUT',json:d});});};
      draw(selected);$('tier-select').addEventListener('change',e=>draw(rows.find(r=>r.id===e.target.value)));
      $('view-content').innerHTML=table(rows,[['id','ID'],['name','名称'],[r=>r.price===null?'待定':r.price,'价格'],['scope','受众'],[r=>r.features.join('；'),'展示能力'],[r=>r.feature_keys.join('<br>'),'feature_keys'],['note','备注']],r=>`<button data-revoke-tier="${r.id}" class="danger">吊销档位</button>`);
      bindButtons('[data-revoke-tier]',async el=>{if(confirm(`吊销档位 ${el.dataset.revokeTier}？新激活与在线续期将被拒绝。`)){await api(`/api/admin/license-tiers/${el.dataset.revokeTier}/revoke`,{method:'POST'});await render('tiers');}});
    },
    async users() {
      const [rows,tiers]=await Promise.all([api('/api/admin/users'),api('/api/license-tiers')]);
      $('view-actions').innerHTML=form('user-form',[{name:'email',label:'授权邮箱',type:'email',required:true},{name:'password',label:'账号口令（至少 8 位）',type:'password',required:true},{name:'tier_id',label:'授权档位',type:'select',options:tiers.map(t=>t.id)}], '创建用户并分配授权');
      $('view-content').innerHTML=table(rows,[['email','邮箱'],['tier_id','档位'],['license_status','状态'],['activated_at','激活时间'],['revoked_at','吊销时间']],r=>`<select data-user-tier="${r.id}">${tiers.map(t=>`<option value="${t.id}" ${t.id===r.tier_id?'selected':''}>${t.id}</option>`).join('')}</select> <button data-change-tier="${r.id}">改档</button> ${r.license_status==='active'?`<button data-revoke-user="${r.id}" class="danger">吊销授权</button>`:''}`);
      bind('user-form',async f=>{await api('/api/admin/users',{method:'POST',json:dataOf(f)});});
      bindButtons('[data-change-tier]',async el=>{const tier_id=document.querySelector(`[data-user-tier="${el.dataset.changeTier}"]`).value;await api(`/api/admin/users/${el.dataset.changeTier}/license`,{method:'PUT',json:{tier_id}});await render('users');});
      bindButtons('[data-revoke-user]',async el=>{if(confirm('吊销该用户授权？其在线续期 access token 同时失效。')){await api(`/api/admin/users/${el.dataset.revokeUser}/license/revoke`,{method:'POST'});await render('users');}});
    },
    async assets() {
      const rows=await api('/api/admin/assets');
      $('view-actions').innerHTML=`<form id="asset-form" class="panel"><div class="form-grid">${['id','kind','license','min_kernel','name','version'].map(n=>`<label>${n}<input name="${n}" required></label>`).join('')}<label class="wide">description<textarea name="description">测试用</textarea></label><label class="wide">bundle 文件<input name="file" type="file" accept=".zip,.marguerite-bundle" required></label></div><div class="actions"><button>上传并进入审核</button></div></form>`;
      $('view-content').innerHTML=table(rows,[['id','ID'],['name','名称'],['kind','类型'],['status','状态'],['visibility','可见性'],['size','字节'],[r=>`<span class="code">${r.sha256}</span>`,'SHA256']],r=>`<select data-visibility="${r.id}">${['public','private','organization'].map(v=>`<option value="${v}" ${v===r.visibility?'selected':''}>${v}</option>`).join('')}</select> <button data-save-visibility="${r.id}">保存可见性</button> <button data-review="approved" data-id="${r.id}">批准</button> <button data-review="rejected" data-id="${r.id}" class="danger">拒绝</button>`);
      $('asset-form').addEventListener('submit',async e=>{e.preventDefault();const fd=new FormData(e.target);const file=fd.get('file');const meta={};['id','kind','license','min_kernel','name','version','description'].forEach(k=>meta[k]=fd.get(k));const body=new FormData();body.append('metadata',JSON.stringify(meta));body.append('file',file);try{await api('/api/admin/assets',{method:'POST',body});await render('assets');toast('上传成功，等待审核');}catch(err){toast(err.message,true);}});
      bindButtons('[data-review]',async el=>{await api(`/api/admin/assets/${el.dataset.id}/review`,{method:'POST',json:{status:el.dataset.review,note:el.dataset.review==='approved'?'后台审核通过':'后台审核拒绝'}});await render('assets');});
      bindButtons('[data-save-visibility]',async el=>{const visibility=document.querySelector(`[data-visibility="${el.dataset.saveVisibility}"]`).value;await api(`/api/admin/assets/${el.dataset.saveVisibility}/visibility`,{method:'PUT',json:{visibility}});await render('assets');});
    },
    async stats() {
      const [summary,rows]=await Promise.all([api('/api/stats/summary'),api('/api/admin/downloads')]);
      $('view-actions').innerHTML=`<div class="stats">${[['assets_total','资产总数'],['downloads_total','下载总数'],['campaigns_active','当前活动']].map(x=>`<div class="stat"><b>${summary[x[0]]}</b>${x[1]}</div>`).join('')}</div><p class="hint">source=${summary.source}</p>`+form('metering-form',[{name:'org_id',label:'组织 ID',required:true},{name:'unit',label:'计费单元',type:'select',options:['token','edg_cache']}], '查询计量');
      $('view-content').innerHTML='<div id="metering-result" class="panel hint">内测功能默认关闭；开启后可输入组织查询。UNMETERED 只显示未知，不显示 0。</div>'+table(rows,[['at','时间'],['asset_id','资产'],[r=>`<span class="code">${r.ip_hash}</span>`,'IP 摘要']]);
      bind('metering-form',async f=>{const d=dataOf(f);const r=await api(`/api/v1/admin/orgs/${encodeURIComponent(d.org_id)}/metering/${d.unit}`);const savings=r.savings_display==='UNKNOWN_PARTIAL_COVERAGE'?'未知（存在未计量路径）':r.savings_display==='NO_DATA'?'无数据':r.savings_display;$('metering-result').textContent=`节省：${savings}；host 已知轮次：${r.host_known_model_tool_rounds}；UNMETERED：${r.unmetered_events}；未接线：${r.not_evaluated_events}；无决策：${r.native_no_decision_events}`;});
    },
    async email() {
      const [config,logs]=await Promise.all([api('/api/admin/smtp'),api('/api/admin/email/logs')]);
      $('view-actions').innerHTML=form('smtp-form',[{name:'host',label:'SMTP host',value:config.host},{name:'port',label:'端口',type:'number',required:true,value:config.port},{name:'tls',label:'STARTTLS',type:'select',options:['true','false']},{name:'username',label:'用户名',value:config.username},{name:'password',label:'密码（留空保持不变）',type:'password'},{name:'from_address',label:'发件人',value:config.from_address},{name:'reply_to',label:'回信地址',value:config.reply_to}], '保存 SMTP')+form('email-form',[{name:'type',label:'模板',type:'select',options:['registration_verification','review_notification','invite','marketing']},{name:'recipient',label:'收件人',required:true},{name:'data',label:'模板变量 JSON',type:'textarea',wide:true,value:'{}'}], '发送并记录');
      $('view-content').innerHTML=table(logs,[['at','时间'],['type','类型'],['recipient','收件人'],['result','结果'],['failure_reason','失败原因']]);
      bind('smtp-form',async f=>{const d=dataOf(f);d.port=Number(d.port);d.tls=d.tls==='true';await api('/api/admin/smtp',{method:'PUT',json:d});});
      bind('email-form',async f=>{const d=dataOf(f);d.data=JSON.parse(d.data);await api('/api/admin/email/send',{method:'POST',json:d});});
      const sendButton=$('email-form').querySelector('button[type="submit"]');
      if(!config.configured){sendButton.disabled=true;$('email-form').insertAdjacentHTML('beforeend','<p class="error">SMTP_NOT_CONFIGURED：先填写 SMTP 主机、端口和发件地址；当前不会发送邮件。</p>');}else{$('email-form').insertAdjacentHTML('beforeend','<p class="hint">配置已保存但尚未验证；成功仅表示 SMTP 服务器已接受。</p>');}
    },
    async payment() {
      const [config,site]=await Promise.all([api('/api/admin/payment'),api('/api/admin/site')]);
      $('view-actions').innerHTML=`<p class="panel hint">当前：${config.configured?'参数已填全，但交易仍未实现':'参数未填全'}；mode=${config.mode}</p>`+form('site-form',[{name:'site_base_url',label:'站点域名 / 对外基址（可空）',wide:true,value:site.site_base_url}], '保存站点基址')+`<p class="panel hint">生效地址：${site.effective_base_url}${site.warning?`；${site.warning}`:''}</p>`+form('payment-form',[{name:'mchid',label:'商户号',value:config.mchid},{name:'appid',label:'AppID',value:config.appid},{name:'api_v3_key',label:'APIv3 密钥（留空不变）',type:'password'},{name:'cert_path',label:'证书路径',value:config.cert_path},{name:'cert_serial',label:'证书序列号',value:config.cert_serial},{name:'notify_url',label:'回调 URL',wide:true,value:config.notify_url}], '保存预留参数');
      $('view-content').innerHTML=empty(views.payment.empty)+`<div class="panel"><button disabled>创建支付订单（不可用）</button><p class="error">${config.configured?'PAYMENT_NOT_IMPLEMENTED：当前版本未接入微信支付交易，不会创建订单。':'PAYMENT_NOT_CONFIGURED：参数未填全，不会创建支付订单。'}</p></div>`;bind('site-form',async f=>{await api('/api/admin/site',{method:'PUT',json:dataOf(f)});});bind('payment-form',async f=>{await api('/api/admin/payment',{method:'PUT',json:dataOf(f)});});
    },
    async applications() {
      const [apps,invites,trials,tiers]=await Promise.all([api('/api/admin/applications'),api('/api/admin/invites'),api('/api/admin/trials'),api('/api/license-tiers')]);
      $('view-actions').innerHTML='<h2>申请队列</h2>'+table(apps,[['email','邮箱'],['reason','理由'],['status','状态'],['created_at','申请时间']],r=>(r.status==='pending'?`<select data-app-tier="${r.id}">${tiers.map(t=>`<option value="${t.id}">${t.id}</option>`).join('')}</select> <button data-app="approved" data-id="${r.id}">通过并发码</button> <button data-app="rejected" data-id="${r.id}" class="danger">拒绝</button>`:`<button data-notify="review_notification" data-email="${r.email}">发送审核通知</button>`));
      $('view-content').innerHTML='<h2>邀请码</h2>'+table(invites,[['email','邮箱'],['tier_id','档位'],[r=>`<span class="code">${r.code}</span>`,'邀请码'],['expires_at','过期时间'],['used_at','使用时间'],['revoked_at','吊销时间']],r=>(!r.used_at&&!r.revoked_at?`<button data-revoke="${r.code}" class="danger">吊销</button> `:'')+`<button data-notify="invite" data-email="${r.email}">发送邀请邮件</button>`)+'<h2>试用记录</h2>'+table(trials,[['email','邮箱'],['status','状态'],['started_at','开始'],['expires_at','结束']]);
      bindButtons('[data-app]',async el=>{const tier_id=document.querySelector(`[data-app-tier="${el.dataset.id}"]`).value;await api(`/api/admin/applications/${el.dataset.id}/review`,{method:'POST',json:{status:el.dataset.app,note:'后台审核',tier_id}});await render('applications');});
      bindButtons('[data-revoke]',async el=>{await api(`/api/admin/invites/${encodeURIComponent(el.dataset.revoke)}/revoke`,{method:'POST'});await render('applications');});
      bindButtons('[data-notify]',async el=>{const type=el.dataset.notify;let data={};if(type==='review_notification'){const row=apps.find(item=>item.email===el.dataset.email);data={status:row.status,note:row.review_note||''};}else{const row=invites.find(item=>item.email===el.dataset.email);data={code:row.code,expires_at:row.expires_at};}await api('/api/admin/email/send',{method:'POST',json:{type,recipient:el.dataset.email,data}});});
    },
    async audit() { const rows=await api('/api/admin/audit');$('view-content').innerHTML=table(rows,[['at','时间'],['action','动作'],['target','目标'],['result','结果'],[r=>`<span class="code">${r.detail}</span>`,'详情']]); }
  };

  $('nav').innerHTML=Object.entries(views).map(([key,v])=>`<button data-view="${key}">${v.title}</button>`).join('');
  document.querySelectorAll('nav button').forEach(b=>b.addEventListener('click',()=>render(b.dataset.view)));
  $('login-form').addEventListener('submit',async e=>{e.preventDefault();$('login-error').textContent='';try{const result=await api('/api/admin/login',{method:'POST',json:{password:$('password').value}});csrf=result.csrf_token;$('login-view').hidden=true;$('admin-view').hidden=false;await render('campaigns');}catch(err){$('login-error').textContent=err.message;}});
  $('logout').addEventListener('click',async()=>{try{await api('/api/admin/logout',{method:'POST'});}finally{location.reload();}});
  api('/api/admin/session').then(result=>{csrf=result.csrf_token||'';$('login-view').hidden=true;$('admin-view').hidden=false;return render('campaigns');}).catch(()=>{});
})();
