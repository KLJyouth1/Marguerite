(function runSettingsPrototype(global) {
  'use strict';

  const namespace = global.MargueriteDemo;
  const DB = namespace.DB;
  const api = namespace.api;

  const state = {
    railQuery: '',
    selectedChallengeId: null,
    offlineStatus: 'idle',
    offlineResult: null,
    offlineError: '',
    selectedBranch: null,
    billingScenario: 'comparable',
    billingData: null,
    billingLoading: false,
    billingError: '',
    activeMode: 'recipe',
    rerunAuthorized: false,
    rerunPending: false,
    rerunMessage: '',
  };

  let toastTimer = null;

  const elements = {
    rail: document.getElementById('settings-rail'),
    railEmpty: document.getElementById('rail-empty'),
    railSearch: document.getElementById('rail-search-input'),
    railSearchClear: document.getElementById('rail-search-clear'),
    byokModel: document.getElementById('byok-model'),
    byokKey: document.getElementById('byok-key'),
    offline: document.getElementById('offline-content'),
    branches: document.getElementById('branch-content'),
    scenarioSwitch: document.getElementById('scenario-switch'),
    qualityGate: document.getElementById('quality-gate'),
    billingTabs: document.getElementById('billing-tabs'),
    runDetail: document.getElementById('run-detail'),
    comparison: document.getElementById('comparison-result'),
    rerunAuthorize: document.getElementById('rerun-authorize'),
    rerunButton: document.getElementById('rerun-button'),
    rerunStatus: document.getElementById('rerun-status'),
    modal: document.getElementById('settings-modal'),
    closedState: document.getElementById('closed-state'),
    toast: document.getElementById('toast'),
    engineVersion: document.getElementById('engine-version'),
  };

  function escapeHtml(value) {
    return String(value)
      .replaceAll('&', '&amp;')
      .replaceAll('<', '&lt;')
      .replaceAll('>', '&gt;')
      .replaceAll('"', '&quot;')
      .replaceAll("'", '&#039;');
  }

  function icon(name, small = false) {
    return `<svg class="icon${small ? ' icon--sm' : ''}" aria-hidden="true"><use href="#icon-${escapeHtml(name)}"></use></svg>`;
  }

  function formatTokens(value) {
    return new Intl.NumberFormat('zh-CN').format(value);
  }

  function formatMoney(value) {
    return new Intl.NumberFormat('en-US', {
      style: 'currency',
      currency: 'USD',
      minimumFractionDigits: 6,
      maximumFractionDigits: 6,
    }).format(value);
  }

  function formatRate(value) {
    return `$${Number(value).toFixed(2)}`;
  }

  function formatPercent(value) {
    return `${Number(value).toFixed(1)}%`;
  }

  function totalTokens(run) {
    return run.inputTokens + run.outputTokens;
  }

  function runCost(run) {
    return (run.inputTokens / 1000000) * run.priceInputPerM
      + (run.outputTokens / 1000000) * run.priceOutputPerM;
  }

  function showToast(message) {
    global.clearTimeout(toastTimer);
    elements.toast.textContent = message;
    elements.toast.classList.add('is-visible');
    toastTimer = global.setTimeout(() => {
      elements.toast.classList.remove('is-visible');
    }, 3200);
  }

  function renderNavigation() {
    const query = state.railQuery.trim().toLocaleLowerCase('zh-CN');
    let visibleItems = 0;
    const groups = DB.navigation.map(group => {
      const items = group.items.filter(item => item.label.toLocaleLowerCase('zh-CN').includes(query));
      visibleItems += items.length;
      if (!items.length) return '';
      return `
        <div class="rail-group">
          <span class="rail-group-label">${escapeHtml(group.label)}</span>
          ${items.map(item => `
            <button
              class="rail-item${item.id === 'provider' ? ' is-active' : ''}"
              type="button"
              data-action="navigate"
              data-section="${escapeHtml(item.id)}"
              aria-current="${item.id === 'provider' ? 'page' : 'false'}"
              title="${escapeHtml(item.label)}"
            >
              ${icon(item.icon, true)}
              <span>${escapeHtml(item.label)}</span>
            </button>
          `).join('')}
        </div>
      `;
    }).join('');

    elements.rail.innerHTML = groups;
    elements.railEmpty.hidden = visibleItems !== 0;
    elements.railSearchClear.hidden = !state.railQuery;
  }

  function renderByok() {
    elements.byokModel.textContent = DB.byok.currentModel;
    elements.byokKey.textContent = DB.byok.currentKey;
  }

  function renderReceipt(result) {
    const { run, evidence, challenge } = result;
    return `
      <section class="receipt" aria-label="离线试做成功回执（演示）">
        <div class="receipt-head">
          <div>
            <h4>离线试做完成 · 成功回执（演示）</h4>
            <p>${escapeHtml(challenge.title)} · ${escapeHtml(run.id)} · Engine ${escapeHtml(challenge.engine)}</p>
          </div>
          <span class="tag tag--success">${icon('check-circle', true)}${escapeHtml(evidence.statusLabel)}</span>
        </div>
        <div class="source-strip" aria-label="运行来源与 provider token">
          <span>source = <strong>${escapeHtml(run.source)}</strong></span>
          <span>provider tokens = <strong>${formatTokens(run.providerTokens)}</strong></span>
          <span>model = <strong>未使用</strong></span>
        </div>
        <div class="receipt-body">
          <div class="artifact-card">
            <span class="artifact-icon">${icon('sheet')}</span>
            <div>
              <h5>${escapeHtml(evidence.artifactName)}</h5>
              <p>${escapeHtml(evidence.artifactSize)} · Excel 工作簿形态（演示）</p>
              <div class="sheet-list" aria-label="演示工作表">
                ${evidence.artifactSheets.map(sheet => `<span>${escapeHtml(sheet)}</span>`).join('')}
              </div>
            </div>
          </div>
          <dl class="evidence-list">
            <div><dt>runId</dt><dd>${escapeHtml(evidence.runId)}</dd></div>
            <div><dt>fixture</dt><dd class="hash-value">${escapeHtml(challenge.fixtureSha256)}</dd></div>
            <div><dt>artifact</dt><dd class="hash-value">${escapeHtml(evidence.artifactSha256)}</dd></div>
          </dl>
        </div>
        <div class="command-wrap">
          <div class="command-label">${icon('terminal', true)}<span>后续独立校验命令（仅展示，不执行）</span></div>
          <div class="command-box">
            <code id="verify-command">${escapeHtml(evidence.command)}</code>
            <button class="button button--ghost button--sm" type="button" data-action="copy-command">
              ${icon('copy', true)}<span>复制命令</span>
            </button>
          </div>
        </div>
        <p class="fine-print receipt-note">${escapeHtml(evidence.receiptNote)} ${escapeHtml(run.qualityNote)}。</p>
      </section>
    `;
  }

  function renderOffline() {
    const challenge = DB.challenge;
    const selected = state.selectedChallengeId === challenge.id;
    const pending = state.offlineStatus === 'loading';

    let outcome = '';
    if (pending) {
      outcome = `
        <div class="offline-loading" role="status" aria-live="polite">
          <span class="spinner" aria-hidden="true"></span>
          <div class="loading-copy">
            <strong>正在本地执行确定性转换…</strong>
            <p>只处理内置演示夹具；没有模型请求，也没有 provider token。</p>
            <ul class="loading-steps">
              <li>读取固定 CSV</li>
              <li>汇总周报工作表</li>
              <li>组装演示回执</li>
            </ul>
          </div>
        </div>
      `;
    } else if (state.offlineStatus === 'error') {
      outcome = `<div class="inline-error" role="alert">${icon('alert')}<span>${escapeHtml(state.offlineError)}</span></div>`;
    } else if (state.offlineStatus === 'success' && state.offlineResult) {
      outcome = renderReceipt(state.offlineResult);
    }

    elements.offline.innerHTML = `
      <article class="challenge-card${selected ? ' is-selected' : ''}">
        <div class="challenge-identity">
          ${icon('file')}
          <div>
            <h4>${escapeHtml(challenge.title)}</h4>
            <p>把销售明细 CSV 转为含摘要、部门明细和异常清单的 Excel 周报。</p>
            <code class="challenge-code">${escapeHtml(challenge.id)}</code>
          </div>
        </div>
        <div class="challenge-action">
          <button class="button ${selected ? 'button--primary' : 'button--ghost'} button--sm" type="button" data-action="select-challenge" ${selected || pending ? 'disabled' : ''}>
            ${selected ? icon('check', true) : ''}<span>${selected ? '已选择此试做' : '选择此试做'}</span>
          </button>
        </div>
      </article>
      <div class="fixture-ledger">
        <div class="fixture-box">
          <dl>
            <dt>输入夹具</dt><dd>${escapeHtml(challenge.fixture.name)}</dd>
            <dt>数据规模</dt><dd>${formatTokens(challenge.fixture.rows)} 行</dd>
            <dt>Engine</dt><dd>${escapeHtml(challenge.engine)}</dd>
          </dl>
          <div class="fixture-columns" aria-label="CSV 列">
            ${challenge.fixture.columns.map(column => `<span>${escapeHtml(column)}</span>`).join('')}
          </div>
        </div>
        <div class="offline-boundary">
          ${icon('wifi-off')}
          <div>
            <strong>deterministic-local，不冒充模型智能</strong>
            <span>${escapeHtml(challenge.fixture.note)}。固定规则只演示转换与回执，provider token 始终为 <code>0</code>。</span>
          </div>
        </div>
      </div>
      <div class="offline-action-row">
        <p class="fine-print">${selected ? '已锁定同一演示夹具，可开始本地试做。' : '先选择此挑战，再启动离线试做。'}</p>
        <button class="button button--primary" type="button" data-action="run-offline" ${!selected || pending ? 'disabled' : ''}>
          ${pending ? '<span class="spinner" aria-hidden="true"></span>' : icon('play', true)}
          <span>${pending ? '正在试做…' : state.offlineStatus === 'success' ? '重新试做（演示）' : '开始离线试做'}</span>
        </button>
      </div>
      ${outcome}
    `;
  }

  function renderBranches() {
    elements.branches.innerHTML = `
      <div class="branch-grid">
        ${DB.branches.map(branch => {
          const selected = state.selectedBranch === branch.id;
          return `
            <article class="branch-card${selected ? ' is-selected' : ''}">
              <div class="branch-card__head">
                ${icon(branch.icon)}
                <h4>${escapeHtml(branch.title)}</h4>
                ${selected ? icon('check-circle', true) : ''}
              </div>
              <p>${escapeHtml(branch.summary)}</p>
              <ul>${branch.facts.map(fact => `<li>${escapeHtml(fact)}</li>`).join('')}</ul>
              <footer>${escapeHtml(branch.footer)}</footer>
              <button class="button ${selected ? 'button--primary' : 'button--ghost'} button--sm branch-card__action" type="button" data-action="select-branch" data-branch="${escapeHtml(branch.id)}" aria-pressed="${selected}">
                <span>${selected ? '已选择此分支' : `选择${branch.id === 'byok' ? ' BYOK' : '本地模型'}分支`}</span>
                ${icon('arrow', true)}
              </button>
            </article>
          `;
        }).join('')}
      </div>
      ${state.selectedBranch ? `
        <p class="branch-selection" role="status">
          ${icon('info', true)}
          <span>当前选择：${escapeHtml(DB.branches.find(branch => branch.id === state.selectedBranch).title)}。原型只说明接入路径，未修改配置。</span>
        </p>
      ` : '<p class="fine-print branch-selection">选择一个分支查看当前路径；此处不会要求或保存真实 Key。</p>'}
    `;
  }

  function comparisonState(runs) {
    const recipe = runs.recipe;
    const direct = runs.direct;
    const expectedChecks = DB.challenge.rubric.length;
    const qualityPassed = [recipe, direct].every(run => (
      run.checksTotal === expectedChecks && run.checksPassed === run.checksTotal
    ));
    const sameTask = recipe.challengeId === direct.challengeId;
    const sameModel = recipe.model === direct.model;
    return {
      qualityPassed,
      sameTask,
      sameModel,
      comparable: qualityPassed && sameTask && sameModel,
    };
  }

  function renderScenarioSwitch() {
    elements.scenarioSwitch.innerHTML = DB.billingScenarios.map(scenario => `
      <button
        class="segment${state.billingScenario === scenario.id ? ' is-active' : ''}"
        type="button"
        data-action="change-scenario"
        data-scenario="${escapeHtml(scenario.id)}"
        aria-pressed="${state.billingScenario === scenario.id}"
        ${state.billingLoading || state.rerunPending ? 'disabled' : ''}
      >${escapeHtml(scenario.label)}</button>
    `).join('');
  }

  function renderQualityGate() {
    const total = DB.challenge.rubric.length;
    if (!state.billingData) {
      elements.qualityGate.innerHTML = `${icon('scale', true)}<span>质量门槛：双方均 ${total}/${total}</span>`;
      return;
    }
    const comparison = comparisonState(state.billingData.runs);
    elements.qualityGate.innerHTML = comparison.comparable
      ? `${icon('check-circle', true)}<span>同任务 · 同模型 · 双方 ${total}/${total}，可比</span>`
      : `${icon('alert', true)}<span>质量或口径未对齐，不可比</span>`;
  }

  function renderBillingTabs() {
    elements.billingTabs.innerHTML = Object.entries(DB.modeLabels).map(([mode, label]) => `
      <button
        class="billing-tab${state.activeMode === mode ? ' is-active' : ''}"
        id="billing-tab-${escapeHtml(mode)}"
        type="button"
        role="tab"
        data-action="change-mode"
        data-mode="${escapeHtml(mode)}"
        aria-selected="${state.activeMode === mode}"
        aria-controls="billing-run-panel"
        tabindex="0"
        ${!state.billingData || state.billingLoading || state.rerunPending ? 'disabled' : ''}
      >${escapeHtml(label)}</button>
    `).join('');
  }

  function renderRun(run, rubric, challenge) {
    const qualityPassed = run.checksPassed === run.checksTotal && run.checksTotal === rubric.length;
    const qualityLabel = qualityPassed
      ? `质量 ${run.checksPassed}/${run.checksTotal} · 同过`
      : `质量 ${run.checksPassed}/${run.checksTotal} · 未通过`;
    return `
      <article class="run-panel" id="billing-run-panel" role="tabpanel" aria-labelledby="billing-tab-${escapeHtml(run.mode)}">
        <div class="run-panel__head">
          <div class="run-identity">
            <h4>${escapeHtml(DB.modeLabels[run.mode])}路径 · ${escapeHtml(challenge.title)}</h4>
            <p>${escapeHtml(run.approach)}</p>
            <code class="model-name">${escapeHtml(run.model)}</code>
          </div>
          <span class="tag ${qualityPassed ? 'tag--success' : 'tag--warning'}">${qualityLabel}</span>
        </div>
        <div class="run-metrics">
          <div class="metric">
            <span class="metric-label">输入 token</span>
            <strong class="metric-value">${formatTokens(run.inputTokens)}</strong>
            <span class="metric-note">服务商回传口径</span>
          </div>
          <div class="metric">
            <span class="metric-label">输出 token</span>
            <strong class="metric-value">${formatTokens(run.outputTokens)}</strong>
            <span class="metric-note">服务商回传口径</span>
          </div>
          <div class="metric">
            <span class="metric-label">合计 token</span>
            <strong class="metric-value">${formatTokens(totalTokens(run))}</strong>
            <span class="metric-note">输入 + 输出，JS 现算</span>
          </div>
          <div class="metric metric--cost">
            <span class="metric-label">估算成本 · 非实付</span>
            <strong class="metric-value metric-value--money">${formatMoney(runCost(run))}</strong>
            <span class="metric-note">token × 演示价格快照，JS 现算</span>
          </div>
        </div>
        <div class="run-audit">
          <div>
            <h5>统一质量 rubric</h5>
            <ul class="quality-checks">
              ${rubric.map((check, index) => {
                const passed = index < run.checksPassed;
                return `<li class="quality-check ${passed ? 'is-pass' : 'is-fail'}">${icon(passed ? 'check-circle' : 'alert', true)}<span>${escapeHtml(check.label)}</span></li>`;
              }).join('')}
            </ul>
          </div>
          <div class="price-ledger">
            <h5>计价口径 / 每百万 token</h5>
            <dl>
              <dt>输入单价</dt><dd>${formatRate(run.priceInputPerM)}</dd>
              <dt>输出单价</dt><dd>${formatRate(run.priceOutputPerM)}</dd>
              <dt>runId</dt><dd>${escapeHtml(run.id)}</dd>
            </dl>
            <p>${escapeHtml(run.priceNote)}；不代表任何服务商真实报价。</p>
          </div>
        </div>
      </article>
    `;
  }

  function renderComparison() {
    if (!state.billingData) {
      elements.comparison.innerHTML = '';
      return;
    }

    const { runs, scenario } = state.billingData;
    const comparison = comparisonState(runs);
    if (!comparison.comparable) {
      const reason = !comparison.qualityPassed
        ? scenario.description
        : '任务或模型口径不一致；请先对齐同任务、同模型和统一质量 rubric。';
      elements.comparison.innerHTML = `
        <div class="incomparable" role="status">
          ${icon('alert')}
          <div>
            <h4>不可比 · 不显示 token 与成本差额</h4>
            <p>${escapeHtml(reason)} 单个运行的原始 token 与估算成本仍保留，不能据此归因配方收益。</p>
          </div>
        </div>
      `;
      return;
    }

    const recipeTokens = totalTokens(runs.recipe);
    const directTokens = totalTokens(runs.direct);
    const tokenDifference = directTokens - recipeTokens;
    const tokenPercent = directTokens === 0 ? 0 : (tokenDifference / directTokens) * 100;
    const recipeCost = runCost(runs.recipe);
    const directCost = runCost(runs.direct);
    const costDifference = directCost - recipeCost;
    const costPercent = directCost === 0 ? 0 : (costDifference / directCost) * 100;

    elements.comparison.innerHTML = `
      <div class="comparison-card">
        <div class="comparison-head">
          ${icon('scale')}
          <div>
            <h4>质量同为 ${rubricLength()}/${rubricLength()}，可以比较</h4>
            <p>配方相对直问；差额与百分比均由上方 token 和演示单价现算。</p>
          </div>
        </div>
        <div class="delta-grid">
          <div class="delta-item">
            <span>token 差额（直问 − 配方）</span>
            <strong class="delta-value">${formatTokens(tokenDifference)}</strong>
            <span>配方减少 ${formatPercent(tokenPercent)}</span>
          </div>
          <div class="delta-item">
            <span>估算成本差额（直问 − 配方）</span>
            <strong class="delta-value">${formatMoney(costDifference)}</strong>
            <span>估算减少 ${formatPercent(costPercent)} · 非实付节省</span>
          </div>
        </div>
      </div>
    `;
  }

  function rubricLength() {
    return DB.challenge.rubric.length;
  }

  function updateRerunControls() {
    const unavailable = state.billingLoading || !state.billingData;
    elements.rerunAuthorize.disabled = state.rerunPending;
    elements.rerunButton.disabled = !state.rerunAuthorized || state.rerunPending || unavailable;
    elements.rerunButton.querySelector('span').textContent = state.rerunPending ? '正在复跑 A/B…' : '复跑 A/B（演示）';
    if (state.rerunMessage) {
      elements.rerunStatus.textContent = state.rerunMessage;
    } else if (unavailable) {
      elements.rerunStatus.textContent = '正在读取同任务账单，暂时不能复跑。';
    } else if (!state.rerunAuthorized) {
      elements.rerunStatus.textContent = '勾选授权后才可复跑；此处仅返回 stub 数据。';
    } else {
      elements.rerunStatus.textContent = '授权已勾选；点击仍只执行本地演示，不触发真实扣费。';
    }
  }

  function renderBilling() {
    renderScenarioSwitch();
    renderQualityGate();
    renderBillingTabs();

    if (state.billingLoading) {
      elements.runDetail.innerHTML = `
        <div class="billing-loading" role="status" aria-label="正在读取演示账单">
          <span class="skeleton"></span><span class="skeleton"></span><span class="skeleton"></span><span class="skeleton"></span>
        </div>
      `;
      elements.comparison.innerHTML = '';
    } else if (state.billingError) {
      elements.runDetail.innerHTML = `<div class="inline-error" role="alert">${icon('alert')}<span>${escapeHtml(state.billingError)}</span></div>`;
      elements.comparison.innerHTML = '';
    } else if (state.billingData) {
      const { runs, rubric, challenge } = state.billingData;
      elements.runDetail.innerHTML = renderRun(runs[state.activeMode], rubric, challenge);
      renderComparison();
    } else {
      elements.runDetail.innerHTML = '';
      elements.comparison.innerHTML = '';
    }

    updateRerunControls();
  }

  async function loadBillingScenario(scenarioId) {
    state.billingScenario = scenarioId;
    state.billingLoading = true;
    state.billingData = null;
    state.billingError = '';
    state.rerunMessage = '';
    renderBilling();
    try {
      const result = await api.getBillingScenario(scenarioId);
      if (state.billingScenario !== scenarioId) return;
      state.billingData = result;
    } catch (error) {
      state.billingError = error instanceof Error ? error.message : '账单 stub 读取失败';
    } finally {
      if (state.billingScenario === scenarioId) {
        state.billingLoading = false;
        renderBilling();
      }
    }
  }

  async function handleOfflineRun() {
    if (!state.selectedChallengeId || state.offlineStatus === 'loading') return;
    state.offlineStatus = 'loading';
    state.offlineResult = null;
    state.offlineError = '';
    renderOffline();
    try {
      const result = await api.runOfflineTrial(state.selectedChallengeId);
      state.offlineResult = result;
      state.offlineStatus = 'success';
      showToast(`离线试做回执已生成（演示）；provider token 为 ${formatTokens(result.run.providerTokens)}。`);
    } catch (error) {
      state.offlineStatus = 'error';
      state.offlineError = error instanceof Error ? error.message : '离线试做 stub 执行失败';
    }
    renderOffline();
  }

  async function handleRerun() {
    if (!state.rerunAuthorized || state.rerunPending || !state.billingData) return;
    state.rerunPending = true;
    state.rerunMessage = '正在执行 A/B 演示复跑；不会发起模型请求或扣费。';
    renderBilling();
    try {
      const result = await api.rerunComparison({
        scenarioId: state.billingScenario,
        authorized: state.rerunAuthorized,
      });
      state.billingData = result;
      state.rerunMessage = '演示复跑已返回 stub 数据；未发起模型请求或扣费。';
      showToast(comparisonState(result.runs).comparable
        ? 'A/B 演示复跑完成，差额已按返回 token 重新计算。'
        : 'A/B 演示复跑完成，质量仍未同过；保持不可比且不计算差额。');
    } catch (error) {
      state.rerunMessage = error instanceof Error ? error.message : '演示复跑失败';
    } finally {
      state.rerunPending = false;
      renderBilling();
    }
  }

  async function copyText(text) {
    if (global.navigator.clipboard && global.isSecureContext) {
      await global.navigator.clipboard.writeText(text);
      return;
    }
    const textarea = document.createElement('textarea');
    textarea.value = text;
    textarea.setAttribute('readonly', '');
    textarea.style.position = 'fixed';
    textarea.style.opacity = '0';
    document.body.appendChild(textarea);
    textarea.select();
    const copied = document.execCommand('copy');
    textarea.remove();
    if (!copied) throw new Error('复制不可用');
  }

  async function handleCopyCommand(button) {
    const command = document.getElementById('verify-command');
    if (!command) return;
    try {
      await copyText(command.textContent);
      const label = button.querySelector('span');
      label.textContent = '已复制';
      showToast('校验命令已复制；原型未执行该命令。');
      global.setTimeout(() => {
        if (label.isConnected) label.textContent = '复制命令';
      }, 1800);
    } catch (error) {
      showToast('无法访问剪贴板，请手动选择命令复制。');
    }
  }

  function selectBranch(branchId, moveFocus = false) {
    if (!DB.branches.some(branch => branch.id === branchId)) return;
    state.selectedBranch = branchId;
    renderBranches();
    if (moveFocus) {
      document.getElementById('branch-module').scrollIntoView({
        behavior: global.matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth',
        block: 'start',
      });
      const target = elements.branches.querySelector(`[data-branch="${branchId}"]`);
      if (target) target.focus({ preventScroll: true });
    }
  }

  function closeSettings() {
    elements.modal.hidden = true;
    elements.closedState.hidden = false;
    elements.closedState.querySelector('button').focus();
  }

  function reopenSettings() {
    elements.closedState.hidden = true;
    elements.modal.hidden = false;
    elements.modal.querySelector('[data-action="close-settings"]').focus();
  }

  document.addEventListener('click', event => {
    const button = event.target.closest('button[data-action]');
    if (!button || button.disabled) return;
    const action = button.dataset.action;

    if (action === 'clear-search') {
      state.railQuery = '';
      elements.railSearch.value = '';
      renderNavigation();
      elements.railSearch.focus();
    } else if (action === 'navigate') {
      if (button.dataset.section !== 'provider') {
        showToast('这是模型提供方局部快照；其他分类仅保留既有导航语境。');
      } else {
        document.getElementById('settings-panel').scrollTo({ top: 0, behavior: 'smooth' });
      }
    } else if (action === 'configure-byok') {
      selectBranch('byok', true);
    } else if (action === 'select-challenge') {
      state.selectedChallengeId = DB.challenge.id;
      state.offlineStatus = 'idle';
      state.offlineResult = null;
      renderOffline();
      const runButton = elements.offline.querySelector('[data-action="run-offline"]');
      if (runButton) runButton.focus();
    } else if (action === 'run-offline') {
      void handleOfflineRun();
    } else if (action === 'copy-command') {
      void handleCopyCommand(button);
    } else if (action === 'select-branch') {
      selectBranch(button.dataset.branch);
    } else if (action === 'change-scenario') {
      if (button.dataset.scenario !== state.billingScenario) {
        void loadBillingScenario(button.dataset.scenario);
      }
    } else if (action === 'change-mode') {
      state.activeMode = button.dataset.mode;
      renderBilling();
    } else if (action === 'rerun-ab') {
      void handleRerun();
    } else if (action === 'close-settings') {
      closeSettings();
    } else if (action === 'reopen-settings') {
      reopenSettings();
    }
  });

  elements.railSearch.addEventListener('input', event => {
    state.railQuery = event.target.value;
    renderNavigation();
  });

  elements.rerunAuthorize.addEventListener('change', event => {
    state.rerunAuthorized = event.target.checked;
    state.rerunMessage = '';
    updateRerunControls();
  });

  function initialize() {
    renderNavigation();
    renderByok();
    renderOffline();
    renderBranches();
    renderBilling();
    elements.engineVersion.textContent = `Engine ${DB.challenge.engine}`;
    void loadBillingScenario(state.billingScenario);
  }

  initialize();
})(window);
