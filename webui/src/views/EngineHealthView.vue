<template>
  <div class="control-stage engine-stage">
    <header class="control-stage__header">
      <div class="control-stage__title-block">
        <h1 class="control-stage__title">{{ t('engineHealth.title') }}</h1>
        <p class="control-stage__subtitle">{{ t('engineHealth.subtitle') }}</p>
      </div>
      <div class="control-stage__actions">
        <button class="btn btn--ghost" @click="loadAll">
          <Icon name="refresh" :size="16" /><span>{{ t('engineHealth.refresh') }}</span>
        </button>
      </div>
    </header>

    <section v-if="error" class="engine-error">{{ error }}</section>

    <!-- 逐数据源降级：一个 RPC 挂住或报错，只让该行变红，另外五个照常渲染。 -->
    <section v-if="loadFailures.length" class="engine-card engine-card--warn" data-testid="engine-load-failures">
      <div class="engine-card__title">
        {{ t('engineHealth.loadPartialTitle', { count: loadFailures.length }) }}
      </div>
      <div
        v-for="failure in loadFailures"
        :key="failure.method"
        class="engine-note"
        :data-testid="`engine-load-failure-${failure.method}`"
      >
        <b>{{ failure.method }}</b> · {{ failure.reason }}
      </div>
    </section>

    <!-- 侧车能力降级：用户唯一会看的地方，必须具体到「丢了哪个能力」 -->
    <section v-if="sidecar?.degraded" class="engine-card engine-card--warn">
      <div class="engine-card__title">{{ t('engineHealth.sidecarDegradedTitle') }}</div>
      <div class="engine-note">{{ sidecarDegraded }}</div>
      <div v-if="sidecar.python" class="engine-note">
        {{ t('engineHealth.sidecarInterpreter', { path: sidecar.python }) }}
      </div>
    </section>

    <!-- 能力健康度 -->
    <section v-if="stats" class="engine-card">
      <div class="engine-card__title">{{ t('engineHealth.capabilitiesTitle') }}</div>
      <div class="engine-pills">
        <span class="engine-pill">{{ t('engineHealth.implemented', { done: stats.implemented, total: stats.total }) }}</span>
        <span class="engine-pill engine-pill--accent">{{ t('engineHealth.real', { count: stats.real }) }}</span>
        <span class="engine-pill">{{ t('engineHealth.partial', { count: stats.partial }) }}</span>
        <span class="engine-pill engine-pill--dim">{{ t('engineHealth.narrative', { count: stats.narrative }) }}</span>
      </div>
      <div v-if="narrative.length" class="engine-note">{{ t('engineHealth.planned', { list: narrative.join(' / ') }) }}</div>
    </section>

    <!-- 接线诊断：只读状态 RPC 的真实读数（此前这些方法只剩后端与测试，界面零入口）。 -->
    <section v-if="diagnostics.length" class="engine-card" data-testid="engine-diagnostics">
      <div class="engine-card__title">
        {{ t('engineHealth.diagnostics.title') }}
        <span class="engine-pill">{{ diagnosticSummary.ok }}/{{ diagnosticSummary.total }}</span>
        <span v-if="diagnosticSummary.timedOut" class="engine-pill engine-pill--dim">
          {{ t('engineHealth.diagnostics.timeoutCount', { count: diagnosticSummary.timedOut }) }}
        </span>
        <span v-if="diagnosticSummary.failed" class="engine-pill engine-pill--dim">
          {{ t('engineHealth.diagnostics.failedCount', { count: diagnosticSummary.failed }) }}
        </span>
      </div>
      <table class="engine-table">
        <tbody>
          <tr v-for="d in diagnostics" :key="d.method">
            <td>
              <div>{{ diagnosticLabel(d.method) }}</div>
              <code class="engine-code">{{ d.method }}</code>
            </td>
            <td :class="d.ok ? 'engine-io' : 'engine-io engine-io--warn'">{{ d.value }}</td>
          </tr>
        </tbody>
      </table>
      <details v-if="diagnosticFailures.length" class="engine-note" data-testid="engine-diagnostic-failures">
        <summary>{{ t('engineHealth.diagnostics.showFailures', { count: diagnosticFailures.length }) }}</summary>
        <ul>
          <li v-for="d in diagnosticFailures" :key="d.method">
            <code class="engine-code">{{ d.method }}</code> — {{ d.reason }} ({{ d.elapsedMs }}ms)
          </li>
        </ul>
      </details>
      <div class="engine-note">{{ t('engineHealth.diagnostics.note') }}</div>
    </section>

    <!-- 运行与诊断：run.liveness.list/get + run.control + run.selfcheck + cache.stats
         + context.inspect + kb.rebuild(.status) 的真实生产调用点。 -->
    <RunDiagnosticsPanel />

    <!-- DeepSeek recipe 诊断：render 看发出去的 prompt，parse 看收回来的原始输出。 -->
    <section class="engine-card" data-testid="engine-deepseek-recipe">
      <div class="engine-card__title">{{ t('engineHealth.tools.title') }}</div>
      <textarea
        v-model="deepseekMessages"
        class="engine-input"
        rows="3"
        :placeholder="t('engineHealth.tools.messagesPlaceholder')"
        :aria-label="t('engineHealth.tools.messagesAria')"
      ></textarea>
      <div class="engine-actions">
        <button class="btn btn--sm btn--ghost" :disabled="deepseekBusy" @click="deepseekOp('render')">{{ t('engineHealth.tools.render') }}</button>
      </div>
      <textarea
        v-model="deepseekRaw"
        class="engine-input"
        rows="2"
        :placeholder="t('engineHealth.tools.rawPlaceholder')"
        :aria-label="t('engineHealth.tools.rawAria')"
      ></textarea>
      <div class="engine-actions">
        <button class="btn btn--sm btn--ghost" :disabled="deepseekBusy || !deepseekRaw.trim()" @click="deepseekOp('parse')">{{ t('engineHealth.tools.parse') }}</button>
      </div>
      <pre v-if="deepseekResult" class="engine-note">{{ deepseekResult }}</pre>
    </section>

    <!-- 会话预算（进程级 SessionState）：get/set 此前只有后端与测试。 -->
    <section class="engine-card" data-testid="engine-session-budget">
      <div class="engine-card__title">{{ t('engineHealth.tools.budgetTitle') }}</div>
      <div class="engine-form__row">
        <input v-model.number="budgetTokensCap" class="engine-input" type="number" :placeholder="t('engineHealth.tools.tokensPlaceholder')" :aria-label="t('engineHealth.tools.tokensPlaceholder')" />
        <input v-model.number="budgetUsdCap" class="engine-input" type="number" :placeholder="t('engineHealth.tools.usdPlaceholder')" :aria-label="t('engineHealth.tools.usdPlaceholder')" />
        <button class="btn btn--sm btn--ghost" :disabled="budgetBusy" @click="sessionBudgetOp('get')">{{ t('engineHealth.tools.get') }}</button>
        <button class="btn btn--sm btn--ghost" :disabled="budgetBusy" @click="sessionBudgetOp('set')">{{ t('engineHealth.tools.set') }}</button>
      </div>
      <pre v-if="budgetResult" class="engine-note">{{ budgetResult }}</pre>
    </section>

    <!-- 系统注册表登记（HKCU）：register/unregister 此前只有后端与测试。 -->
    <section class="engine-card" data-testid="engine-registry">
      <div class="engine-card__title">{{ t('engineHealth.tools.registryTitle') }}</div>
      <div class="engine-actions">
        <button class="btn btn--sm btn--ghost" :disabled="registryBusy" @click="registryOp('registry.register')">{{ t('engineHealth.tools.register') }}</button>
        <button class="btn btn--sm btn--ghost" :disabled="registryBusy" @click="registryOp('registry.unregister')">{{ t('engineHealth.tools.unregister') }}</button>
        <button class="btn btn--sm btn--ghost" :disabled="registryBusy" @click="registryOp('registry.status')">{{ t('engineHealth.tools.status') }}</button>
      </div>
      <pre v-if="registryResult" class="engine-note">{{ registryResult }}</pre>
    </section>

    <!-- 提示词契约诊断：按会话查最近 N 次组装与安全阀回退原因。 -->
    <section class="engine-card" data-testid="engine-prompt-contract">
      <div class="engine-card__title">{{ t('engineHealth.tools.contractTitle') }}</div>
      <div class="engine-form__row">
        <input v-model="contractSession" class="engine-input" type="text" :placeholder="t('engineHealth.tools.contractSessionPlaceholder')" :aria-label="t('engineHealth.tools.contractTitle')" />
        <button class="btn btn--sm btn--ghost" :disabled="contractBusy || !contractSession.trim()" @click="loadContractReport">
          {{ t('engineHealth.tools.generate') }}
        </button>
      </div>
      <pre v-if="contractReport" class="engine-note">{{ contractReport }}</pre>
    </section>

    <!-- 能力路由报告：后端有真实决策与历史摘要，此前前端零引用。 -->
    <section class="engine-card" data-testid="engine-capability-router-report">
      <div class="engine-card__title">{{ t('engineHealth.tools.routerTitle') }}</div>
      <div class="engine-form__row">
        <input v-model="routerSession" class="engine-input" type="text" :placeholder="t('engineHealth.tools.routerSessionPlaceholder')" :aria-label="t('engineHealth.tools.routerTitle')" />
        <button class="btn btn--sm btn--ghost" :disabled="routerBusy || !routerSession.trim()" @click="loadRouterReport">
          {{ t('engineHealth.tools.viewRouter') }}
        </button>
      </div>
      <pre v-if="hasLiveReport(routerReport)" class="engine-note">{{ JSON.stringify(routerReport).slice(0, 800) }}</pre>
      <div v-else-if="routerError" class="engine-note">{{ routerError }}</div>
      <div v-else-if="routerLoaded" class="engine-note" data-testid="engine-capability-router-report-empty">
        {{ t('engineHealth.liveReportEmpty') }}
      </div>
    </section>

    <!-- 能量预算报告：按会话读固定/边际/后台开销；缺省返回全部会话。 -->
    <section class="engine-card" data-testid="engine-budget-energy-report">
      <div class="engine-card__title">{{ t('engineHealth.tools.energyTitle') }}</div>
      <div class="engine-form__row">
        <input v-model="energySession" class="engine-input" type="text" :placeholder="t('engineHealth.tools.energySessionPlaceholder')" :aria-label="t('engineHealth.tools.energyTitle')" />
        <button class="btn btn--sm btn--ghost" :disabled="energyBusy" @click="loadEnergyReport">
          {{ t('engineHealth.tools.viewLedger') }}
        </button>
      </div>
      <pre v-if="hasLiveReport(energyReport)" class="engine-note">{{ JSON.stringify(energyReport).slice(0, 800) }}</pre>
      <div v-else-if="energyError" class="engine-note">{{ energyError }}</div>
      <div v-else-if="energyLoaded" class="engine-note" data-testid="engine-budget-energy-report-empty">
        {{ t('engineHealth.liveReportEmpty') }}
      </div>
    </section>

    <!-- 复用决策审计：use_skill 前置检查的真实裁决（reuse/new/blocked + 豁免理由 + 检索证据）。
         此前只有后端与测试；这里把「为什么允许新建 / 为什么被拦」摆到界面上。 -->
    <section class="engine-card" data-testid="engine-reuse-decisions">
      <div class="engine-card__title">
        Reuse decision audit <code class="engine-code">code.reuse.decisions</code>
        <span v-if="reuseReport && Array.isArray(reuseReport.items)" class="engine-pill">{{ reuseReport.count }}</span>
      </div>
      <div v-if="reuseError" class="engine-note engine-io--warn" data-testid="engine-reuse-decisions-error">{{ reuseError }}</div>
      <template v-else-if="reuseReport && Array.isArray(reuseReport.items)">
        <table v-if="reuseReport.items.length" class="engine-table">
          <thead>
            <tr>
              <th>skill</th>
              <th>decision</th>
              <th>exemption</th>
              <th>hits</th>
              <th>reason / evidence</th>
              <th>time</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="row in reuseReport.items" :key="row.id" :data-testid="`reuse-decision-${row.id}`">
              <td><b>{{ row.skill }}</b></td>
              <td :class="reuseDecisionClass(row.decision)">{{ row.decision }}</td>
              <td>{{ row.exemption }}</td>
              <td>{{ row.hitCount }}</td>
              <td>
                {{ row.reason }}
                <code class="engine-code">{{ row.query }} → {{ row.topHits.join(', ') || '—' }}</code>
              </td>
              <td class="engine-io">{{ formatEpochSeconds(row.createdAt) }}</td>
            </tr>
          </tbody>
        </table>
        <div v-else class="engine-note" data-testid="engine-reuse-decisions-empty">No reuse decisions recorded yet.</div>
      </template>
      <div v-else class="engine-note">{{ t('engineHealth.liveReportEmpty') }}</div>
    </section>

    <!-- 写入量自观测（W7）。这一轮「少写盘」的收益没有功能症状——撤掉照样跑得对，
         于是会在下次重构里悄悄流失，所以唯一守住它的办法是把读数摆在界面上。
         读数缺失（旧网关不带 io 段）时整块不渲染，不摆一片「—」冒充有数据。 -->
    <section v-if="ioAvailable(io)" class="engine-card">
      <div class="engine-card__title">{{ t('engineHealth.io.title') }}</div>
      <table class="engine-table">
        <tbody>
          <tr v-for="row in ioReadings" :key="row.id">
            <td>{{ row.name }}</td>
            <td :class="row.warn ? 'engine-io engine-io--warn' : 'engine-io'">{{ row.value }}</td>
          </tr>
        </tbody>
      </table>
      <div class="engine-note">{{ t('engineHealth.io.note') }}</div>
    </section>

    <!-- 模型档案 -->
    <section v-if="models" class="engine-card">
      <div class="engine-card__title">{{ t('engineHealth.profilesTitle') }}</div>
      <div v-if="!models.ok" class="engine-note">{{ models.error }}</div>
      <table v-else class="engine-table">
        <thead>
          <tr>
            <th>{{ t('engineHealth.colProfile') }}</th>
            <th>provider / model</th>
            <th>{{ t('engineHealth.colKind') }}</th>
            <th>{{ t('engineHealth.colPrimary') }}</th>
            <th>{{ t('engineHealth.colCopilot') }}</th>
            <th></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="p in models.profiles" :key="p.id">
            <td><b>{{ p.label }}</b><code class="engine-code">{{ p.id }}</code></td>
            <td>{{ p.provider }} / {{ p.model }}</td>
            <td>{{ p.kind }} {{ p.builtin ? t('engineHealth.builtinSuffix') : '' }}</td>
            <td>{{ p.active ? t('engineHealth.currentMark') : '' }}</td>
            <td>{{ p.copilot ? t('engineHealth.copilotMark') : '' }}</td>
            <td class="engine-actions">
              <button class="btn btn--sm btn--primary" :disabled="busy || p.active" @click="setActive(p.id)">{{ t('engineHealth.setPrimary') }}</button>
              <button class="btn btn--sm btn--ghost" :disabled="busy || p.copilot" @click="setCopilot(p.id)">{{ t('engineHealth.setCopilot') }}</button>
              <button class="btn btn--sm btn--ghost" :disabled="probingId === p.id" @click="probeModel(p.id)">{{ probingId === p.id ? t('engineHealth.probing') : t('engineHealth.probeConnect') }}</button>
              <button class="btn btn--sm btn--ghost" :disabled="busy || p.active" @click="removeModel(p.id)">{{ t('common.delete') }}</button>
            </td>
          </tr>
        </tbody>
      </table>
      <div v-if="probeLatest" class="engine-note">
        <b>{{ t('engineHealth.probeReportTitle') }}</b>
        <code class="engine-code">{{ probeLatest.provider }} / {{ probeLatest.model }}</code>
        <span class="engine-pill" :class="probeLatest.usable ? 'engine-pill--accent' : ''">{{ probeLatest.usable ? t('engineHealth.probeUsable') : t('engineHealth.probeBlocked') }}</span>
        <div>{{ probeLatest.summary }}</div>
        <ul>
          <li v-for="c in probeLatest.checks ?? []" :key="c.id">
            <code>{{ c.verdict }}</code> <b>{{ c.label }}</b> — {{ c.detail }}<template v-if="c.fix"> · {{ c.fix }}</template>
          </li>
        </ul>
        <div v-if="autoDeclaredId === probeLatest.id">{{ t('engineHealth.autoDeclared') }}</div>
      </div>
      <div v-if="models && models.ok" class="engine-actions engine-actions--footer">
        <button class="btn btn--sm btn--ghost" :disabled="busy || !models.copilot" @click="setCopilot('')">{{ t('engineHealth.disableCopilot') }}</button>
        <button class="btn btn--sm btn--ghost" :disabled="busy" @click="openModelConfig">{{ t('engineHealth.openConfig') }}</button>
      </div>
      <div class="engine-form">
        <div class="engine-form__title">{{ t('engineHealth.addProfileTitle') }}</div>
        <div class="engine-form__row">
          <input v-model="newModel.id" class="engine-input" :placeholder="t('engineHealth.idPlaceholder')" />
          <select v-model="newModel.provider" class="engine-input">
            <option value="custom">custom</option>
            <option value="openai">openai</option>
            <option value="deepseek">deepseek</option>
            <option value="anthropic">anthropic</option>
            <option value="ollama">ollama</option>
          </select>
          <input v-model="newModel.model" class="engine-input" :placeholder="t('engineHealth.modelPlaceholder')" />
          <input v-model="newModel.baseUrl" class="engine-input" :placeholder="t('engineHealth.baseUrlPlaceholder')" />
          <select v-model="newModel.kind" class="engine-input">
            <option value="cloud">cloud</option>
            <option value="custom">custom</option>
            <option value="local">{{ t('engineHealth.kindLocal') }}</option>
          </select>
          <button class="btn btn--sm btn--primary" :disabled="busy || !newModel.id || !newModel.model" @click="addModel">{{ t('engineHealth.add') }}</button>
        </div>
        <div v-if="newModel.kind === 'local'" class="engine-form__checks">
          <label class="engine-check"><input type="checkbox" v-model="newModel.weightsPresent" /> {{ t('engineHealth.weightsPresent') }}</label>
          <label class="engine-check"><input type="checkbox" v-model="newModel.runtimeSupports" /> {{ t('engineHealth.runtimeSupports') }}</label>
          <label class="engine-check"><input type="checkbox" v-model="newModel.requireGate" /> {{ t('engineHealth.requireGate') }}</label>
          <label class="engine-check"><input type="checkbox" v-model="newModel.force" /> {{ t('engineHealth.forceSkipGate') }}</label>
          <input v-model="newModel.catalogId" class="engine-input engine-input--sm" :placeholder="t('engineHealth.catalogIdPlaceholder')" />
        </div>
        <div v-if="modelError" class="engine-note">{{ modelError }}</div>
        <GateReport v-if="gateResult" :report="gateResult" />
      </div>
    </section>

    <!-- 重型运行时 -->
    <section v-if="runtimes.length" class="engine-card">
      <div class="engine-card__title">{{ t('engineHealth.runtimesTitle') }}</div>
      <div v-for="r in runtimes" :key="r.kind" class="runtime-row">
        <div class="runtime-row__head">
          <span class="runtime-badge">{{ r.status }}</span>
          <b>{{ r.label }}</b>
          <span class="runtime-engine">{{ r.engine }}</span>
        </div>
        <p class="runtime-download">{{ t('engineHealth.downloadSource') }}<a class="runtime-link" :href="firstUrl(r.download)" target="_blank" rel="noopener">{{ r.download }}</a></p>
        <p class="runtime-note">{{ r.guidance }}</p>
      </div>
    </section>

    <!-- MCP 服务器管理 -->
    <section v-if="mcp" class="engine-card">
      <div class="engine-card__title">{{ t('engineHealth.mcpTitle') }}</div>
      <div v-if="!mcp.ok" class="engine-note">{{ mcp.error }}</div>
      <table v-if="mcp.servers?.length" class="engine-table">
        <thead>
          <tr>
            <th>{{ t('engineHealth.colName') }}</th>
            <th>url / command</th>
            <th>{{ t('engineHealth.colActions') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="s in mcp.servers || []" :key="s.name">
            <td><b>{{ s.name }}</b></td>
            <td>{{ s.url || (s.command + ' ' + s.args.join(' ')) }}</td>
            <td class="engine-actions">
              <button class="btn btn--sm btn--ghost" :disabled="busy" @click="probeMcp(s.name)">{{ t('engineHealth.probe') }}</button>
              <button class="btn btn--sm btn--ghost" :disabled="busy" @click="removeMcp(s.name)">{{ t('common.delete') }}</button>
            </td>
          </tr>
        </tbody>
      </table>
      <div v-else class="engine-note">{{ t('engineHealth.mcpEmpty') }}</div>
      <div v-for="(text, name) in probeResults" :key="name" class="engine-note"><b>{{ name }}</b>：{{ text }}</div>
      <div class="engine-form">
        <div class="engine-form__title">{{ t('engineHealth.addMcpTitle') }}</div>
        <div class="engine-form__row">
          <input v-model="newMcp.name" class="engine-input" :placeholder="t('engineHealth.mcpNamePlaceholder')" />
          <input v-model="newMcp.url" class="engine-input" :placeholder="t('engineHealth.mcpUrlPlaceholder')" />
          <input v-model="newMcp.command" class="engine-input" :placeholder="t('engineHealth.mcpCommandPlaceholder')" />
          <button class="btn btn--sm btn--primary" :disabled="busy || !newMcp.name || (!newMcp.url && !newMcp.command)" @click="addMcp">{{ t('engineHealth.add') }}</button>
        </div>
      </div>
    </section>

    <!-- MCP 宿主运行时状态：配置清单（上表）之外，进程到底起没起、握手过没过、
         空闲多久、最后一次错误是什么。callVerified=false 的诚实性注记原样呈现：
         「握手通过」不等于「调用验证过」。 -->
    <section class="engine-card" data-testid="engine-mcp-host-status">
      <div class="engine-card__title">MCP host runtime <code class="engine-code">mcp.servers.status</code></div>
      <div v-if="mcpHostError" class="engine-note engine-io--warn" data-testid="engine-mcp-host-status-error">{{ mcpHostError }}</div>
      <template v-else-if="mcpHostStatus?.ok">
        <table v-if="mcpHostStatus.servers?.length" class="engine-table">
          <thead>
            <tr>
              <th>{{ t('engineHealth.colName') }}</th>
              <th>status</th>
              <th>pid</th>
              <th>idle</th>
              <th>tools</th>
              <th>lastError</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="row in mcpHostStatus.servers" :key="row.name" :data-testid="`mcp-host-${row.name}`">
              <td><b>{{ row.name }}</b><code class="engine-code">{{ row.endpoint || '—' }}</code></td>
              <td :class="row.status === 'failed' ? 'engine-io engine-io--warn' : 'engine-io'">{{ row.statusText }}</td>
              <td class="engine-io">{{ row.pid ?? '—' }}</td>
              <td class="engine-io">{{ row.idleSecs == null ? '—' : `${row.idleSecs}s` }}</td>
              <td class="engine-io">{{ row.tools.length }}</td>
              <td class="engine-io">{{ row.lastError || '—' }}</td>
            </tr>
          </tbody>
        </table>
        <div v-else class="engine-note">{{ t('engineHealth.mcpEmpty') }}</div>
        <div v-if="mcpHostStatus.note" class="engine-note" data-testid="engine-mcp-host-status-note">{{ mcpHostStatus.note }}</div>
      </template>
      <div v-else class="engine-note">{{ t('engineHealth.liveReportEmpty') }}</div>
    </section>

    <!-- 任务执行质量（长时任务台账） -->
    <section v-if="longTasks.length" class="engine-card">
      <div class="engine-card__title">{{ t('engineHealth.qualityTitle') }}</div>
      <div class="engine-pills">
        <span class="engine-pill">{{ t('engineHealth.qTotal', { count: qualityStats.total }) }}</span>
        <span class="engine-pill engine-pill--accent">{{ t('engineHealth.qRunning', { count: qualityStats.running }) }}</span>
        <span class="engine-pill">{{ t('engineHealth.qCompleted', { count: qualityStats.completed, rate: qualityStats.completionRate }) }}</span>
        <span class="engine-pill">{{ t('engineHealth.qFailed', { count: qualityStats.failed }) }}</span>
        <span class="engine-pill">{{ t('engineHealth.qPaused', { count: qualityStats.paused }) }}</span>
        <span class="engine-pill engine-pill--dim">{{ t('engineHealth.qInterrupted', { count: qualityStats.interrupted }) }}</span>
        <span class="engine-pill">{{ t('engineHealth.qCheckpoints', { count: qualityStats.checkpoints }) }}</span>
        <span class="engine-pill">{{ t('engineHealth.qRetries', { count: qualityStats.retries }) }}</span>
      </div>
      <div class="engine-pills engine-pills--score">
        <span class="engine-pill engine-pill--accent">{{ t('engineHealth.qScore', { score: qualityScore }) }}</span>
        <span class="engine-pill">{{ qualityGrade }}</span>
        <span class="engine-pill engine-pill--dim">{{ t('engineHealth.qFormula') }}</span>
      </div>
      <table class="engine-table">
        <thead>
          <tr>
            <th>{{ t('engineHealth.colTask') }}</th>
            <th>{{ t('engineHealth.colStatus') }}</th>
            <th>{{ t('engineHealth.colRetries') }}</th>
            <th>{{ t('engineHealth.colCheckpoints') }}</th>
            <th>{{ t('engineHealth.colSilence') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="task in recentTasks" :key="task.taskId">
            <td><b>{{ task.goal || task.taskId }}</b></td>
            <td>{{ task.status }}</td>
            <td>{{ task.retryCount }}/{{ task.maxRetries }}</td>
            <td>{{ task.checkpoints?.length ?? 0 }}</td>
            <td :data-testid="`silence-${task.taskId}`" :class="silenceClass(task)">{{ silenceText(task) }}</td>
          </tr>
        </tbody>
      </table>
    </section>

    <!-- 运行时模式 -->
    <section v-if="mode" class="engine-card">
      <div class="engine-card__title">{{ t('engineHealth.modeTitle') }}</div>
      <div class="engine-pills">
        <span class="engine-pill engine-pill--accent">{{ t('engineHealth.current', { mode: modeLabel }) }}</span>
      </div>
      <div class="engine-actions engine-actions--footer">
        <button
          v-for="k in modeKinds"
          :key="k.kind"
          class="btn btn--sm"
          :class="mode.kind === k.kind || mode.mode === k.kind ? 'btn--primary' : 'btn--ghost'"
          :disabled="busy"
          @click="switchMode(k.kind)"
        >{{ k.label }}</button>
      </div>
    </section>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { sidecarDegradedText, type SidecarHealth } from '@/utils/engine/sidecarHealth'
import { ioAvailable, ioRows, type IoHealth } from '@/utils/engine/ioHealth'
import Icon from '@/components/Icon.vue'
import RunDiagnosticsPanel from '@/components/engine/RunDiagnosticsPanel.vue'
import GateReport from '@/components/model/GateReport.vue'
import type { GateReport as GateReportData } from '@/components/model/gateTypes'
import { useRpcStore } from '@/stores/rpc'
import { useActiveMode, switchActiveMode } from '@/composables/useActiveMode'
import { fetchMcpServersStatus, type McpServersStatusReport } from '@/api/mcpHostStatus'
import { fetchReuseDecisions, type ReuseDecisionReport } from '@/api/reuseDecisions'

const rpc = useRpcStore()
const { t } = useI18n()

interface RuntimeItem { kind: string; label: string; bundled: boolean; status: string; engine: string; download: string; guidance: string }
interface ModelProfile { id: string; label: string; provider: string; model: string; kind: string; builtin: boolean; active: boolean; copilot: boolean; capabilities?: Record<string, unknown> }
interface ModelsPayload { ok: boolean; active?: string; copilot?: string | null; profiles: ModelProfile[]; error?: string }
interface ProfilesAddResult extends ModelsPayload { code?: string; gate?: GateReportData }
interface ProbeCheck { id: string; label: string; verdict: string; detail: string; evidence: string; fix?: string }
interface ProbeReport { ok: boolean; id?: string; label?: string; usable?: boolean; summary?: string; provider?: string; model?: string; baseUrl?: string; checks?: ProbeCheck[]; error?: string }
interface CapStats { total: number; real: number; partial: number; implemented: number; narrative: number }
interface CapabilitiesPayload { stats?: CapStats; narrativeIds?: string[] }
interface McpServer { name: string; command: string; args: string[]; env: string[]; url?: string | null }
interface McpPayload { ok: boolean; servers?: McpServer[]; error?: string }
interface ProbePayload { ok: boolean; server: string; url: string; tools?: Array<{ name: string; description: string }>; error?: string }
interface LongTask {
  taskId: string
  goal: string
  status: string
  startedAtMs: number
  lastHeartbeatMs: number
  retryCount: number
  maxRetries: number
  checkpoints: Array<{ stage: string; state: unknown; timestampMs: number }>
  /** 后端台账的静默读数；旧网关不带时按「无读数」呈现，不猜。 */
  silentSeconds?: number
  silenceLevel?: 'active' | 'quiet' | 'poke' | 'stuck' | string
  processAlive?: boolean
}
interface LongTasksPayload { tasks: LongTask[] }

const error = ref('')
const busy = ref(false)
const stats = ref<CapStats | null>(null)
const narrative = ref<string[]>([])
const models = ref<ModelsPayload | null>(null)
// 模型连通性探测（models.profiles.probe）：按档案保存最近一次预检报告。
const probeReports = ref<Record<string, ProbeReport>>({})
const probingId = ref('')
const probeLatestId = ref('')
const autoDeclaredId = ref('')
const probeLatest = computed<ProbeReport | null>(() => probeReports.value[probeLatestId.value] ?? null)
const runtimes = ref<RuntimeItem[]>([])
const mcp = ref<McpPayload | null>(null)
const newMcp = ref({ name: '', url: '', command: '' })
const newModel = ref({ id: '', provider: 'custom', model: '', baseUrl: '', kind: 'cloud', catalogId: '', weightsPresent: false, runtimeSupports: true, requireGate: true, force: false })
const probeResults = ref<Record<string, string>>({})
const modelError = ref('')
// 手写表单的 gate 报告（kind=local 复用前移的 shipped gate）；与 LocalModelsView 共享同一渲染组件。
const gateResult = ref<GateReportData | null>(null)
const longTasks = ref<LongTask[]>([])
/** 首屏各数据源各自的失败/超时；不用全局 error，避免一行挂住把整页判死。 */
interface LoadFailure { method: string; reason: string; timedOut: boolean }
const loadFailures = ref<LoadFailure[]>([])

// MCP 宿主运行时状态（mcp.servers.status）：与配置清单 mcp.servers.list 分开加载，
// 失败只降级到本卡，不牵连 MCP 管理表。
const mcpHostStatus = ref<McpServersStatusReport | null>(null)
const mcpHostError = computed(() => {
  const report = mcpHostStatus.value
  if (report && report.ok === false) return report.error || t('engineHealth.loadFailed')
  const failure = loadFailures.value.find(f => f.method === 'mcp.servers.status')
  return failure ? `${failure.method}: ${failure.reason}` : ''
})

// 复用决策审计（code.reuse.decisions）：失败是 resolve 形态 { items:[], error }，
// 必须显式判别 error，不能把读取失败渲染成「没有决策记录」。
const reuseReport = ref<ReuseDecisionReport | null>(null)
const reuseError = computed(() => {
  const report = reuseReport.value
  if (report?.error) return `code.reuse.decisions: ${report.error}`
  const failure = loadFailures.value.find(f => f.method === 'code.reuse.decisions')
  return failure ? `${failure.method}: ${failure.reason}` : ''
})

function reuseDecisionClass(decision: string): string {
  if (decision === 'blocked') return 'engine-io engine-io--warn'
  if (decision === 'reuse') return 'engine-io engine-io--reuse'
  return 'engine-io'
}

/** 审计时间是 epoch 秒；0/缺失显示破折号，不伪造 1970 年。 */
function formatEpochSeconds(seconds: number): string {
  if (!seconds) return '—'
  return new Date(seconds * 1000).toISOString().slice(0, 19).replace('T', ' ')
}

// Share the single runtime-mode ref (upgrade-masterplan §6 阶段 D). EngineHealth
// now reflects mode switches made anywhere, instantly — no local polling.
const { activeMode } = useActiveMode()
const mode = activeMode

const modeKinds = [
  { kind: 'plan', label: 'Plan' },
  { kind: 'agent', label: 'Agent' },
  { kind: 'ensemble', label: 'Ensemble' },
  { kind: 'bloom', label: 'Bloom' },
  { kind: 'omni-transcend', label: 'OmniTranscend' },
]

const modeLabel = computed(() => {
  const m = mode.value
  if (!m) return '—'
  const kinds: Record<string, string> = { plan: 'Plan', agent: 'Agent', ensemble: 'Ensemble', bloom: 'Bloom', 'omni-transcend': 'OmniTranscend' }
  const k = m.kind ?? m.mode ?? ''
  return kinds[k] ?? k ?? '—'
})

const qualityStats = computed(() => {
  const tasks = longTasks.value
  const count = (s: string) => tasks.filter(x => x.status === s).length
  return {
    total: tasks.length,
    running: count('running') + count('resumed'),
    paused: count('paused'),
    completed: count('completed'),
    failed: count('failed'),
    interrupted: count('interrupted'),
    checkpoints: tasks.reduce((n, x) => n + (x.checkpoints?.length ?? 0), 0),
    retries: tasks.reduce((n, x) => n + (x.retryCount ?? 0), 0),
    completionRate: tasks.length ? Math.round((count('completed') / tasks.length) * 100) : 0,
  }
})

const qualityScore = computed(() => {
  const tasks = longTasks.value
  if (!tasks.length) return 0
  const done = tasks.filter(x => x.status === 'completed').length
  const fail = tasks.filter(x => x.status === 'failed').length
  const intr = tasks.filter(x => x.status === 'interrupted').length
  const retries = tasks.reduce((n, x) => n + (x.retryCount ?? 0), 0)
  const cps = tasks.reduce((n, x) => n + (x.checkpoints?.length ?? 0), 0)
  const completion = (done / tasks.length) * 100
  const penalty = ((fail + intr) / tasks.length) * 45
  const checkpointBonus = Math.min((cps / tasks.length) * 8, 12)
  const retryPenalty = Math.min(retries * 6, 18)
  const raw = completion * 0.9 + checkpointBonus - penalty * 0.6 - retryPenalty
  return Math.max(0, Math.min(100, Math.round(raw)))
})

const qualityGrade = computed(() => {
  const s = qualityScore.value
  if (s >= 90) return t('engineHealth.gradeExcellent')
  if (s >= 75) return t('engineHealth.gradeGood')
  if (s >= 60) return t('engineHealth.gradePass')
  return t('engineHealth.gradeNeedsWork')
})

const recentTasks = computed(() => [...longTasks.value].sort((a, b) => b.startedAtMs - a.startedAtMs).slice(0, 8))

/** 只有仍在跑的任务才有「静默」语义；已结束任务显示破折号，不能把进程退出说成异常。 */
function taskIsLive(task: LongTask): boolean {
  return task.status === 'running' || task.status === 'resumed'
}

function silenceClass(task: LongTask): string {
  if (!taskIsLive(task)) return 'engine-silence'
  if (task.silenceLevel === 'stuck' || task.processAlive === false) return 'engine-silence engine-silence--warn'
  if (task.silenceLevel === 'poke') return 'engine-silence engine-silence--poke'
  return 'engine-silence'
}

function silenceText(task: LongTask): string {
  if (!taskIsLive(task)) return '—'
  const level = task.silenceLevel || 'active'
  const label = level === 'stuck'
    ? t('engineHealth.silenceStuck')
    : level === 'poke'
      ? t('engineHealth.silencePoke')
      : level === 'quiet'
        ? t('engineHealth.silenceQuiet')
        : t('engineHealth.silenceActive')
  const parts = [label]
  if (level !== 'active' && typeof task.silentSeconds === 'number') {
    parts.push(t('engineHealth.silenceSeconds', { seconds: task.silentSeconds }))
  }
  if (task.processAlive === true) parts.push(t('engineHealth.silenceAlive'))
  else if (task.processAlive === false) parts.push(t('engineHealth.silenceDead'))
  return parts.join(' · ')
}

function firstUrl(download: string): string {
  const m = download.match(/https?:\/\/[^\s|]+/)
  return m ? m[0] : 'https://www.google.com'
}

async function safe<T>(fn: () => Promise<T>, label?: string): Promise<T | null> {
  try { return await fn() } catch (e) {
    const msg = e instanceof Error ? e.message : String(e)
    error.value = label ? `${label}: ${msg}` : msg
    return null
  }
}

/**
 * 首屏单数据源加载：逐条超时 + 只登记到 loadFailures。
 * `health` 会做多次只读 SQLite open，侧车卡住时可能十几秒不返回；若直接进
 * `Promise.all`，整页会停在空白态。这里让每个方法独立超时，其余数据照常渲染。
 */
async function loadSource<T>(method: string, fn: () => Promise<T>): Promise<T | null> {
  const ms = diagnosticTimeoutMs()
  try {
    return await withDiagnosticTimeout(fn(), method, ms)
  } catch (e) {
    const timedOut = e instanceof DiagnosticTimeoutError
    const reason = timedOut
      ? t('engineHealth.diagnostics.timeoutAfter', { ms })
      : e instanceof Error ? e.message : String(e)
    loadFailures.value = [...loadFailures.value, { method, reason, timedOut }]
    return null
  }
}

// 侧车能力预检结论（`health.sidecar`）。字段全部可选：旧网关不带这个键。
const sidecar = ref<SidecarHealth | null>(null)

// 写入量自观测结论（`health.io`）。同样按可选处理：取不到 = 整块不渲染。
const io = ref<IoHealth | null>(null)

/**
 * 接线诊断：把「有实现但界面零入口」的只读状态 RPC 集中到引擎健康页。
 *
 * 这不是装饰性占位：每一项都真的调用对应 RPC，失败/旧网关缺方法时如实标注。
 * 这些能力此前只有后端与测试，用户在任何界面都看不到；EngineHealthView 是
 * 它们的自然落点（引擎状态总览），不新增页面。
 */
interface DiagnosticReading {
  method: string
  ok: boolean
  value: string
  /** 失败原因（超时 / RPC 报错 / 不支持）；成功项为 undefined。 */
  reason?: string
  /** true = 本条是单调用超时，不是网关返回错误。 */
  timedOut?: boolean
  elapsedMs?: number
}

const DIAGNOSTIC_METHODS = [
  'memory.synapse.status',
  'memory.tiered.status',
  'codeintel.status',
  'model.tokenizer.status',
  'terminal.backends.status',
  'guard.permission_matrix.status',
  'registry.status',
  'host.metrics',
  'harness.status',
  'tasks.checkpoint.list',
  'plans.list',
  'devices.status',
  // 长稳量具（台账 LS-01 / 审计 R16）：事件总线丢帧 + 网关响应通道溢出的只读快照。
  // 没有消费端的 RPC 等于装饰接通，所以读数在这里接线。
  'events.health',
] as const

/**
 * 接线诊断的行名。方法名是排障用的二级信息（表格里降级为小字），
 * 正文先说「这一行在检查什么」，避免整块读起来像 RPC 清单。
 */
const DIAGNOSTIC_LABELS: Record<string, string> = {
  'memory.synapse.status': '记忆突触',
  'memory.tiered.status': '分层记忆',
  'codeintel.status': '代码索引',
  'model.tokenizer.status': '模型分词器',
  'terminal.backends.status': '终端后端',
  'guard.permission_matrix.status': '权限矩阵',
  'registry.status': '系统注册表',
  'host.metrics': '主机指标',
  'harness.status': '执行框架',
  'tasks.checkpoint.list': '任务检查点',
  'plans.list': '计划列表',
  'devices.status': '设备状态',
  'events.health': '事件总线',
}

function diagnosticLabel(method: string): string {
  return DIAGNOSTIC_LABELS[method] || method
}

const diagnostics = ref<DiagnosticReading[]>([])
const contractSession = ref('')
const contractBusy = ref(false)
const contractReport = ref('')
const registryBusy = ref(false)
const registryResult = ref('')
const deepseekMessages = ref('')
const deepseekRaw = ref('')
const deepseekBusy = ref(false)
const deepseekResult = ref('')

async function deepseekOp(op: 'render' | 'parse') {
  if (deepseekBusy.value) return
  deepseekBusy.value = true
  deepseekResult.value = ''
  try {
    if (op === 'render') {
      if (!deepseekMessages.value.trim()) {
        deepseekResult.value = '请先填写消息 JSON'
        return
      }
      let messages: unknown
      try { messages = JSON.parse(deepseekMessages.value) } catch {
        deepseekResult.value = 'messages 不是合法 JSON'
        return
      }
      const data = await rpc.call<Record<string, unknown>>('model.deepseek.render', { messages })
      deepseekResult.value = `model.deepseek.render: ${JSON.stringify(data).slice(0, 400)}`
    } else {
      const data = await rpc.call<Record<string, unknown>>('model.deepseek.parse', { raw: deepseekRaw.value })
      deepseekResult.value = `model.deepseek.parse: ${JSON.stringify(data).slice(0, 400)}`
    }
  } catch (e) {
    deepseekResult.value = `model.deepseek.${op} 失败：${e instanceof Error ? e.message : String(e)}`
  } finally { deepseekBusy.value = false }
}

const budgetTokensCap = ref<number | ''>('')
const budgetUsdCap = ref<number | ''>('')
const budgetBusy = ref(false)
const budgetResult = ref('')

async function sessionBudgetOp(op: 'get' | 'set') {
  if (budgetBusy.value) return
  budgetBusy.value = true
  budgetResult.value = ''
  try {
    const params: Record<string, unknown> = {}
    if (op === 'set') {
      if (budgetTokensCap.value !== '' && Number.isFinite(Number(budgetTokensCap.value))) {
        params.tokens_cap = Number(budgetTokensCap.value)
      }
      if (budgetUsdCap.value !== '' && Number.isFinite(Number(budgetUsdCap.value))) {
        params.usd_cap = Number(budgetUsdCap.value)
      }
    }
    const method = op === 'get' ? 'session.budget.get' : 'session.budget.set'
    const data = await rpc.call<Record<string, unknown>>(method, params)
    budgetResult.value = `${method}: ${JSON.stringify(data).slice(0, 300)}`
  } catch (e) {
    budgetResult.value = `session.budget.${op} 失败：${e instanceof Error ? e.message : String(e)}`
  } finally { budgetBusy.value = false }
}

async function registryOp(method: 'registry.register' | 'registry.unregister' | 'registry.status') {
  if (registryBusy.value) return
  registryBusy.value = true
  registryResult.value = ''
  try {
    const data = await rpc.call<Record<string, unknown>>(method, {})
    registryResult.value = `${method}: ${JSON.stringify(data).slice(0, 300)}`
  } catch (e) {
    registryResult.value = `${method} 失败：${e instanceof Error ? e.message : String(e)}`
  } finally { registryBusy.value = false }
}

/** 只读报告的预览条数：两条报告共用同一上限，避免各写一处魔法数。 */
const REPORT_LIMIT = 10

async function loadContractReport() {
  const session = contractSession.value.trim()
  if (!session || contractBusy.value) return
  contractBusy.value = true
  contractReport.value = ''
  try {
    const data = await rpc.call<Record<string, unknown>>('prompt.contract.report', { session, limit: REPORT_LIMIT })
    contractReport.value = JSON.stringify(data).slice(0, 600)
  } catch (e) {
    contractReport.value = `prompt.contract.report 失败：${e instanceof Error ? e.message : String(e)}`
  } finally { contractBusy.value = false }
}

/** 只读报告是否有可展示内容；`null` / `{}` 都算「后端未返回」。 */
function hasLiveReport(value: unknown): boolean {
  if (value == null) return false
  if (typeof value !== 'object') return true
  return Object.keys(value as Record<string, unknown>).length > 0
}

const routerSession = ref('')
const routerBusy = ref(false)
const routerLoaded = ref(false)
const routerReport = ref<unknown>(null)
const routerError = ref('')

async function loadRouterReport() {
  const session = routerSession.value.trim()
  if (!session || routerBusy.value) return
  if (!rpc.supportsMethod('capability.router.report')) {
    routerError.value = t('engineHealth.diagnostics.unsupported')
    routerLoaded.value = true
    return
  }
  routerBusy.value = true
  routerError.value = ''
  routerReport.value = null
  try {
    routerReport.value = await rpc.call<unknown>('capability.router.report', { session, limit: REPORT_LIMIT })
  } catch (e) {
    routerError.value = `capability.router.report 失败：${e instanceof Error ? e.message : String(e)}`
  } finally {
    routerBusy.value = false
    routerLoaded.value = true
  }
}

const energySession = ref('')
const energyBusy = ref(false)
const energyLoaded = ref(false)
const energyReport = ref<unknown>(null)
const energyError = ref('')

async function loadEnergyReport() {
  if (energyBusy.value) return
  if (!rpc.supportsMethod('budget.energy.report')) {
    energyError.value = t('engineHealth.diagnostics.unsupported')
    energyLoaded.value = true
    return
  }
  energyBusy.value = true
  energyError.value = ''
  energyReport.value = null
  try {
    const session = energySession.value.trim()
    energyReport.value = await rpc.call<unknown>(
      'budget.energy.report',
      session ? { sessionKey: session } : {},
    )
  } catch (e) {
    energyError.value = `budget.energy.report 失败：${e instanceof Error ? e.message : String(e)}`
  } finally {
    energyBusy.value = false
    energyLoaded.value = true
  }
}

/** 只展示可读的少量关键字段；没有已知键时退回标量摘要，不铺 JSON、不吐 `[object Object]`。 */
function formatDiagnosticValue(value: unknown): string {
  if (value == null) return '—'
  if (Array.isArray(value)) return `${value.length} 项`
  if (typeof value !== 'object') return String(value)
  const outer = value as Record<string, unknown>
  const body = outer.data && typeof outer.data === 'object' && !Array.isArray(outer.data)
    ? outer.data as Record<string, unknown>
    : outer
  const keys = ['ok', 'status', 'count', 'total', 'items', 'tasks', 'plans', 'checkpoints',
    'files', 'symbols', 'nodes', 'edges', 'rss', 'entity_count', 'indexed', 'registered',
    'degraded', 'problems', 'indexConsistent', 'configured', 'transport', 'airgap']
  const parts: string[] = []
  for (const key of keys) {
    if (!(key in body)) continue
    const raw = body[key]
    // 嵌套对象直接跳过：`status=[object Object]` 是纯噪音，展开也不属于一行诊断。
    if (raw !== null && typeof raw === 'object' && !Array.isArray(raw)) continue
    parts.push(`${key}=${Array.isArray(raw) ? raw.length : String(raw)}`)
  }
  if (parts.length) return parts.slice(0, 6).join(' · ')
  // 没有已知键：只保留标量字段，且过滤路径/文件类值（内部绝对路径不该当正文）。
  const generic = Object.entries(body)
    .filter(([key, raw]) => raw != null
      && typeof raw !== 'object'
      && !/path|file|dir|url/i.test(key))
    .slice(0, 5)
    .map(([key, raw]) => `${key}=${String(raw)}`)
  return generic.length ? generic.join(' · ') : '已返回（无可读字段）'
}

/**
 * 单调用超时：默认 3s；`?diagTimeout=<ms>` 或 localStorage
 * `marguerite-diagnostics-timeout-ms` 可覆盖（排障与验收用）。
 *
 * 为什么要逐条超时：12 个只读方法此前用 `Promise.all` 全等待 —— 只要有一个
 * 方法不返回（慢查询 / 侧车卡住），整张诊断卡就永远空白，用户看到的是
 * 「诊断一直转圈」。单条超时 + `allSettled` 让 11 条成功读数照常渲染，
 * 超时项单独标注。
 */
const DIAGNOSTIC_TIMEOUT_DEFAULT_MS = 3000

function diagnosticTimeoutMs(): number {
  const q = new URLSearchParams(window.location.search).get('diagTimeout')
  const stored = localStorage.getItem('marguerite-diagnostics-timeout-ms')
  const n = Number(q ?? stored ?? '')
  return Number.isFinite(n) && n >= 50 ? n : DIAGNOSTIC_TIMEOUT_DEFAULT_MS
}

class DiagnosticTimeoutError extends Error {
  constructor(method: string) {
    super(`diagnostic timeout: ${method}`)
  }
}

function withDiagnosticTimeout<T>(pending: Promise<T>, method: string, ms: number): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined
  const timeout = new Promise<never>((_, reject) => {
    timer = setTimeout(() => reject(new DiagnosticTimeoutError(method)), ms)
  })
  return Promise.race([pending, timeout]).finally(() => {
    if (timer) clearTimeout(timer)
  })
}

async function loadDiagnostics() {
  const timeoutMs = diagnosticTimeoutMs()
  const settled = await Promise.allSettled(
    DIAGNOSTIC_METHODS.map(async (method): Promise<DiagnosticReading> => {
      if (!rpc.supportsMethod(method)) {
        const reason = t('engineHealth.diagnostics.unsupported')
        return { method, ok: false, value: reason, reason, elapsedMs: 0 }
      }
      const started = performance.now()
      try {
        const data = await withDiagnosticTimeout(rpc.call(method, {}), method, timeoutMs)
        return {
          method,
          ok: true,
          value: formatDiagnosticValue(data),
          elapsedMs: Math.round(performance.now() - started),
        }
      } catch (e) {
        // 失败已通过返回值 { ok:false, reason } 呈现；补日志便于按 method 聚合诊断失败。
        console.warn(`EngineHealthView: diagnostic ${method} failed`, e)
        const elapsedMs = Math.round(performance.now() - started)
        const timedOut = e instanceof DiagnosticTimeoutError
        const reason = timedOut
          ? t('engineHealth.diagnostics.timeoutAfter', { ms: timeoutMs })
          : (e instanceof Error ? e.message : String(e))
        return { method, ok: false, value: reason, reason, timedOut, elapsedMs }
      }
    }),
  )
  diagnostics.value = settled.map((r, i) =>
    r.status === 'fulfilled'
      ? r.value
      : {
          method: DIAGNOSTIC_METHODS[i],
          ok: false,
          value: String(r.reason),
          reason: String(r.reason),
          elapsedMs: 0,
        },
  )
}

const diagnosticSummary = computed(() => {
  const total = diagnostics.value.length
  const ok = diagnostics.value.filter((d) => d.ok).length
  const timedOut = diagnostics.value.filter((d) => d.timedOut).length
  return { total, ok, timedOut, failed: total - ok - timedOut }
})

const diagnosticFailures = computed(() => diagnostics.value.filter((d) => !d.ok))

// 文案逻辑抽到 `utils/engine/sidecarHealth` / `utils/engine/ioHealth`（纯函数、有单测）：
// 视图只负责"要不要渲染"，不负责"怎么说清影响 / 怎么把读数排成行"。
// `params` 转 `never`：vue-i18n 的 `t` 是按 messages schema 推导的重载签名，
// 这里传的是运行时拼出来的参数对象，类型层无法静态验证 —— 断言在这里，
// 而不是把 util 的类型放宽（那会让所有调用点都失去检查）。
const engineTranslate = (key: string, params?: Record<string, unknown>) => t(key, params as never)
const sidecarDegraded = computed(() => sidecarDegradedText(sidecar.value, engineTranslate))
const ioReadings = computed(() => ioRows(io.value, engineTranslate))

async function loadAll() {
  error.value = ''
  busy.value = true
  try {
    // 冷加载竞态守卫：WS 仍处于 connecting 时先等连接就绪，避免把「未就绪」
    // 当成加载失败，把 `not connected (state: connecting)` 裸串渲染给用户。
    if (!rpc.isConnected) await rpc.waitForConnection(10_000)
    loadFailures.value = []
    const [rt, mp, caps, mc, lr, hl, mhs, rd] = await Promise.all([
      loadSource('runtime.status', () => rpc.call<RuntimeItem[]>('runtime.status', {})),
      loadSource('models.profiles.list', () => rpc.call<ModelsPayload>('models.profiles.list', {})),
      loadSource('plans.capabilities', () => rpc.call<CapabilitiesPayload>('plans.capabilities', {})),
      loadSource('mcp.servers.list', () => rpc.call<McpPayload>('mcp.servers.list', {})),
      loadSource('long_running.list', () => rpc.call<LongTasksPayload>('long_running.list', {})),
      // 侧车能力预检（缺依赖时 degraded=true）+ 写入量读数：都不属于"加载失败"，取不到就保持 null。
      // 自 W7 起 `health` 会做三次只读 SQLite open 和两个目录扫描，所以这份数据**只在手动刷新时
      // 取一次**，不给这个视图加轮询（心跳请走协议层 ping，见 `core/src/gateway/system.rs` 的 health 文档）。
      loadSource('health', () => rpc.call<{ sidecar?: SidecarHealth | null; io?: IoHealth | null }>('health', {})),
      // MCP 宿主运行时 + 复用决策审计：同样逐源降级，失败只标红各自卡片。
      loadSource('mcp.servers.status', () => fetchMcpServersStatus()),
      loadSource('code.reuse.decisions', () => fetchReuseDecisions(20)),
    ])
    if (rt) runtimes.value = Array.isArray(rt) ? rt : []
    if (mp) models.value = mp
    // `mode` is the shared activeMode ref; hydration is owned by useActiveMode
    // (App.vue initActiveMode). Do NOT overwrite it here — that would race the
    // live subscription and mask a real-time switch.
    if (caps) { stats.value = caps.stats ?? null; narrative.value = caps.narrativeIds ?? [] }
    if (mc) mcp.value = mc
    if (lr) longTasks.value = Array.isArray(lr.tasks) ? lr.tasks : []
    if (hl) { sidecar.value = hl.sidecar ?? null; io.value = hl.io ?? null }
    if (mhs) mcpHostStatus.value = mhs
    if (rd) reuseReport.value = rd
    // 诊断读数独立加载：任一方法失败不应把整页标成「加载失败」。
    void loadDiagnostics()
  } catch (e) {
    error.value = `${t('engineHealth.loadFailed')}: ${e instanceof Error ? e.message : String(e)}`
  } finally {
    busy.value = false
  }
}

async function setActive(id: string) {
  busy.value = true
  const r = await safe(() => rpc.call<ModelsPayload>('models.profiles.set_active', { id }))
  if (r) models.value = r
  busy.value = false
}

async function setCopilot(id: string) {
  busy.value = true
  const r = await safe(() => rpc.call<ModelsPayload>('models.profiles.set_copilot', { id: id || null }))
  if (r) models.value = r
  busy.value = false
}

/**
 * 打开本地模型配置文件（`models.json`）。
 *
 * 为什么分两步 RPC 而不是前端拼路径：路径真值在 Rust 侧（`Config::config_dir()`），
 * 它随运行形态变化（用户级 `~/.marguerite` / 便携版 / 测试注入），前端硬编码绝对路径
 * 必然在别人的机器上错。这里先向 Rust 要路径，再用**既有的**
 * `artifacts.open_in_system { path }` 交给系统默认程序打开（该 RPC 支持裸 path）。
 *
 * 文件不存在时**如实提示**路径与原因，不假装打开成功——`models.json` 只在第一次
 * 改动模型档案时才落盘，新装环境本来就可能还没有。
 */
async function openModelConfig() {
  busy.value = true
  try {
    const info = await safe(
      () => rpc.call<{ ok: boolean; path: string; exists: boolean }>('models.config_path', {}),
      t('engineHealth.configPathFailed'),
    )
    if (!info?.path) return
    if (!info.exists) {
      error.value = t('engineHealth.configMissing', { path: info.path })
      return
    }
    const opened = await safe(
      () => rpc.call<{ code?: number; message?: string }>('artifacts.open_in_system', { path: info.path }),
      t('engineHealth.openConfigFailed'),
    )
    if (opened && typeof opened.code === 'number' && opened.code !== 0) {
      error.value = opened.message || t('engineHealth.openConfigFailed')
    } else if (opened) {
      error.value = ''
    }
  } finally {
    busy.value = false
  }
}

async function addModel() {
  modelError.value = ''
  busy.value = true
  const nm = newModel.value
  const params: Record<string, unknown> = {
    id: nm.id,
    provider: nm.provider,
    model: nm.model,
    baseUrl: nm.baseUrl,
    label: nm.id,
    kind: nm.kind,
  }
  // kind=local 时复用前移的 shipped gate：透传 catalogId / 权重就位 / 运行时支持 / 强制策略。
  if (nm.kind === 'local') {
    if (nm.catalogId) params.catalogId = nm.catalogId
    params.weightsPresent = nm.weightsPresent
    params.runtimeSupports = nm.runtimeSupports
    params.requireGate = nm.requireGate
    if (nm.force) params.force = true
  }
  const r = await safe(() => rpc.call<ProfilesAddResult>('models.profiles.add', params))
  if (r && r.ok) {
    models.value = r
    gateResult.value = r.gate ?? null
    // 用户抱怨「添加模型不能自动连接快速测试」：新增成功后立刻联网预检（自动探测）。
    void probeModel(nm.id)
    newModel.value = { id: '', provider: 'custom', model: '', baseUrl: '', kind: 'cloud', catalogId: '', weightsPresent: false, runtimeSupports: true, requireGate: true, force: false }
  } else if (r) {
    // 命中 shipped gate 阻断时透明回显错误与错误码（如 gate.blocked），并渲染六要素报告。
    modelError.value = (r.error ?? t('engineHealth.addFailed')) + (r.code ? ` (${r.code})` : '')
    gateResult.value = r.gate ?? null
  } else {
    modelError.value = t('engineHealth.addFailed')
    gateResult.value = null
  }
  busy.value = false
}

async function removeModel(id: string) {
  busy.value = true
  const r = await safe(() => rpc.call<ModelsPayload>('models.profiles.remove', { id }))
  if (r) models.value = r
  busy.value = false
}

function capabilitiesDeclared(p: ModelProfile): boolean {
  const c = (p.capabilities ?? {}) as Record<string, unknown>
  return [c.text, c.imageInput, c.image_input, c.imageOutput, c.image_output, c.videoOutput, c.video_output].some(Boolean)
}

// 联网预检：GET /models + 一次 max_tokens=1 请求（后端 preflight，报告不含密钥明文）。
async function probeModel(id: string): Promise<ProbeReport | null> {
  probingId.value = id
  const r = await safe(() => rpc.call<ProbeReport>('models.profiles.probe', { id }))
  probingId.value = ''
  if (!r) return null
  if (r.ok === false) return r
  probeReports.value = { ...probeReports.value, [id]: r }
  probeLatestId.value = id
  await autoDeclareTextCapability(id, r)
  return r
}

// 探测通过（usable 且 live_request=pass）且该档案未声明任何能力时，
// 自动声明 text 能力 —— 只补缺失，绝不覆盖用户已声明的能力。
async function autoDeclareTextCapability(id: string, report: ProbeReport): Promise<void> {
  const live = (report.checks ?? []).find((c) => c.id === 'live_request')
  if (!report.usable || (live?.verdict ?? '').toLowerCase() !== 'pass') return
  const p = models.value?.profiles.find((x) => x.id === id)
  if (!p || capabilitiesDeclared(p)) return
  const res = await safe(() => rpc.call<ModelsPayload>('models.profiles.set_capabilities', { id, capabilities: { text: true } }))
  if (res?.ok) {
    models.value = res
    autoDeclaredId.value = id
  }
}

async function addMcp() {
  busy.value = true
  const r = await safe(() => rpc.call<McpPayload>('mcp.servers.add', { name: newMcp.value.name, url: newMcp.value.url, command: newMcp.value.command }))
  if (r) {
    mcp.value = { ...r, servers: r.servers ?? mcp.value?.servers ?? [] }
    if (r.ok) newMcp.value = { name: '', url: '', command: '' }
  }
  busy.value = false
}

async function removeMcp(name: string) {
  busy.value = true
  const r = await safe(() => rpc.call<McpPayload>('mcp.servers.remove', { name }))
  if (r) mcp.value = { ...r, servers: r.servers ?? mcp.value?.servers ?? [] }
  busy.value = false
}

async function probeMcp(name: string) {
  busy.value = true
  const r = await safe(() => rpc.call<ProbePayload>('mcp.servers.probe', { name }))
  if (r) {
    const names = (r.tools ?? []).map(tool => tool.name).join(', ')
    probeResults.value[name] = r.ok
      ? t('engineHealth.probeOk', { count: (r.tools ?? []).length, names })
      : (r.error ?? t('engineHealth.probeFailed'))
  }
  busy.value = false
}

async function switchMode(kind: string) {
  busy.value = true
  // Optimistic + broadcast-driven via the shared store; the live
  // `session.event.mode.changed` frame keeps `mode` in sync app-wide.
  await switchActiveMode(kind)
  busy.value = false
}

onMounted(loadAll)
</script>

<style scoped>
.engine-stage { padding: 24px 28px; max-width: 1100px; margin: 0 auto; }
.engine-error { margin: var(--sp-4) 0; padding: var(--sp-3) var(--sp-4); background: color-mix(in srgb, var(--danger) 10%, var(--card)); border: 1px solid color-mix(in srgb, var(--danger) 30%, transparent); border-radius: var(--radius-sm); color: var(--danger); font-size: var(--fs-xs); }
.engine-card { margin-top: var(--sp-4); padding: var(--sp-4); background: var(--card); border: 1px solid var(--border); border-radius: var(--radius-md); }
/* 降级不是错误：用 warn 色描边而不是 danger 底色，避免与真正的加载失败混淆。 */
.engine-card--warn {
  border-color: color-mix(in srgb, var(--warn) 40%, var(--border));
  background: color-mix(in srgb, var(--warn) 6%, var(--card));
}
.engine-card--warn .engine-card__title { color: var(--warn); }
.engine-card__title { font-size: var(--fs-xs); font-weight: 600; margin-bottom: var(--sp-3); }
.engine-pills { display: flex; flex-wrap: wrap; gap: var(--sp-2); }
.engine-pill { padding: var(--sp-1) var(--sp-3); border-radius: 999px; background: color-mix(in srgb, var(--text) 8%, var(--card)); font-size: var(--fs-xs); }
.engine-pill--accent { color: var(--accent); }
.engine-pill--dim { color: var(--text-dim); }
.engine-note { margin-top: var(--sp-2); font-size: var(--fs-xs); color: var(--text-dim); }
.engine-table { width: 100%; border-collapse: collapse; font-size: var(--fs-xs); }
/* 表格里有 MCP url / 解释器绝对路径这类无空格长串：允许任意断行，否则
   1440 宽也会把右侧列推出容器（B7 长文本溢出）。内边距回 4px 栅格。 */
.engine-table th, .engine-table td { text-align: left; padding: var(--sp-2); border-bottom: 1px solid var(--hairline); overflow-wrap: anywhere; }
.engine-code { display: block; font-family: var(--font-mono); font-size: var(--fs-2xs); color: var(--text-dim); }
/* 写入量读数：等宽便于纵向对比，warn 只上色不加底色（与「降级不是错误」同一口径）。 */
.engine-io { font-family: var(--font-mono); font-size: var(--fs-2xs); color: var(--text-dim); }
.engine-io--warn { color: var(--warn); font-weight: 600; }
.engine-io--reuse { color: var(--accent); font-weight: 600; }
.engine-silence { color: var(--text-dim); font-size: var(--fs-2xs); }
.engine-silence--poke { color: var(--warn); }
.engine-silence--warn { color: var(--danger); font-weight: 600; }
.engine-actions { display: flex; gap: var(--sp-2); flex-wrap: wrap; align-items: center; }
.engine-actions--footer { margin-top: var(--sp-3); }
.runtime-row { border-top: 1px solid var(--hairline); padding: var(--sp-3) 0; }
.runtime-row__head { display: flex; gap: var(--sp-3); align-items: center; }
.runtime-badge { padding: 2px 8px; border-radius: 999px; background: color-mix(in srgb, var(--accent) 12%, var(--card)); color: var(--accent); font-size: var(--fs-2xs); }
.runtime-engine { font-size: var(--fs-xs); color: var(--text-dim); }
.runtime-download { margin: var(--sp-2) 0 var(--sp-1); font-size: var(--fs-xs); word-break: break-all; }
.runtime-link { color: var(--accent); text-decoration: none; }
.runtime-note { margin: 0; font-size: var(--fs-xs); color: var(--text-dim); }
.engine-form { margin-top: var(--sp-3); border-top: 1px solid var(--hairline); padding-top: var(--sp-3); }
.engine-form__title { font-size: var(--fs-xs); font-weight: 600; margin-bottom: var(--sp-2); }
.engine-form__row { display: flex; gap: var(--sp-2); flex-wrap: wrap; align-items: center; }
.engine-form__checks { display: flex; flex-wrap: wrap; gap: var(--sp-4); align-items: center; margin-top: var(--sp-2); font-size: var(--fs-xs); color: var(--text-dim); }
.engine-check { display: inline-flex; align-items: center; gap: var(--sp-2); cursor: pointer; }
.engine-check input { width: 14px; height: 14px; accent-color: var(--accent); }
.engine-input { --field-border: var(--border-strong); flex: 1; min-width: 140px; padding: 7px 9px; border: 1px solid var(--field-border); border-radius: var(--radius-sm); background: var(--bg-surface-2); color: var(--text); font-size: var(--fs-xs); }
.engine-input--sm { flex: 1 1 240px; min-width: 200px; }
.engine-pills--score { margin-top: var(--sp-2); }
</style>
